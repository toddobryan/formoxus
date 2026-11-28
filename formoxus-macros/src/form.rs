//! `form!` — the parser, and the `FormSpec` chain it expands into.
//!
//! Split by grammar region. This file holds the top-level entries; each
//! submodule owns one nested grammar and the errors that grammar can raise.

mod button;
mod classes;
mod field;
mod spec_path;
mod suggest;
pub(crate) mod widget;

pub(crate) use button::ButtonInfo;
pub(crate) use classes::ClassEntry;
pub(crate) use field::{FieldBody, FieldSpec};
pub(crate) use spec_path::{SpecPath, option_checks, probe, project, project_peeled};
use widget::WidgetFit;
pub(crate) use widget::WidgetRef;

use std::collections::HashSet;

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{quote, quote_spanned};
use syn::{
    Expr, Ident, Path, Result, Token, braced,
    ext::IdentExt,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
};

use suggest::edit_distance;

pub(crate) fn impl_form(input: TokenStream2) -> TokenStream2 {
    match syn::parse2::<FormSpecInput>(input) {
        Ok(spec) => spec.expand(),
        Err(err) => err.to_compile_error(),
    }
}

/// Every label casing, keyed by a string that IS what that casing does to the
/// words "label case".
///
/// That is the whole trick: `"Label-Case"` does not *describe* Train case, it
/// *demonstrates* it, so nobody has to remember whether "Title Case" means
/// spaces or whether camel is upper or lower. It also means the table is
/// checkable rather than merely documented — `the_key_is_what_the_case_does`
/// in the consumer suite asserts that every string here really is
/// `"label_case".to_case(variant)`, so an edit to either side that breaks the
/// correspondence fails rather than quietly turning a key into a lie.
const LABEL_CASES: [(&str, &str); 11] = [
    ("labelCase", "CamelLower"),
    ("LabelCase", "CamelCapitalized"),
    ("label-case", "KebabLower"),
    ("Label-Case", "KebabCapitalized"),
    ("LABEL-CASE", "KebabAllCaps"),
    ("label_case", "SnakeLower"),
    ("Label_Case", "SnakeCapitalized"),
    ("LABEL_CASE", "SnakeAllCaps"),
    ("Label Case", "Title"),
    ("label case", "Lower"),
    ("LABEL CASE", "AllCaps"),
];

mod kw {
    syn::custom_keyword!(label_case);
    syn::custom_keyword!(browser_validation);
    syn::custom_keyword!(live_validation);
    syn::custom_keyword!(on);
    syn::custom_keyword!(off);
    syn::custom_keyword!(title);
    syn::custom_keyword!(validator);
    syn::custom_keyword!(buttons);
    syn::custom_keyword!(classes);
    syn::custom_keyword!(classes_plus);
}

#[derive(Debug)]
pub(crate) struct FormSpecInput {
    pub(crate) target: Path,
    pub(crate) entries: Vec<Entry>,
}

#[derive(Debug)]
struct FormSpecMeta {
    model_type: Path,
    title: Option<Expr>,
    use_browser_validation: Option<bool>,
    live_validation: Option<bool>,
    label_case: Option<Ident>,
    classes: Option<Expr>,
    classes_plus: Vec<ClassEntry>,
    validator: Option<Expr>,
    buttons: Vec<ButtonInfo>,
    field_specs: Vec<FieldSpec>,
}

impl FormSpecMeta {
    fn new(model_type: Path) -> Self {
        Self {
            model_type,
            title: None,
            use_browser_validation: None,
            live_validation: None,
            label_case: None,
            classes: None,
            classes_plus: Vec::new(),
            validator: None,
            buttons: Vec::new(),
            field_specs: Vec::new(),
        }
    }
}

impl FormSpecInput {
    // One line over since the spec took its list (`with_types`, decision AB);
    // it is the one place the whole expansion is assembled.
    #[allow(clippy::too_many_lines)]
    fn expand(self) -> TokenStream2 {
        let mut fsm: FormSpecMeta = FormSpecMeta::new(self.target);
        for e in self.entries {
            match e {
                Entry::Title(expr) => fsm.title = Some(expr),
                Entry::BrowserValidation(value) => fsm.use_browser_validation = Some(value),
                Entry::LiveValidation(value) => fsm.live_validation = Some(value),
                Entry::LabelCase(ident) => fsm.label_case = Some(ident),
                Entry::Classes(expr) => fsm.classes = Some(expr),
                Entry::ClassesPlus(entries) => fsm.classes_plus = entries,
                Entry::Validator(expr) => fsm.validator = Some(expr),
                // The whole body, not field by field: adding a key should touch
                // `FieldBody` and nothing else.
                Entry::Field { path, body } => {
                    fsm.field_specs.push(FieldSpec { path, body: *body });
                }
                Entry::Buttons(buttons) => fsm.buttons = buttons,
            }
        }

        let model_type: Path = fsm.model_type;
        let title: Option<TokenStream2> = fsm.title.map(|t| {
            quote! {
                .with_title(&#t)
            }
        });
        let label_case: Option<TokenStream2> = fsm.label_case.map(|c| {
            quote! {
                .with_label_case(::formoxus::label_case::LabelCase::#c)
            }
        });
        let use_browser_validation: Option<TokenStream2> = fsm.use_browser_validation.map(|ubv| {
            quote! {
                .with_use_browser_validation(#ubv)
            }
        });
        let live_validation: Option<TokenStream2> = fsm.live_validation.map(|live| {
            quote! {
                .with_live_validation(#live)
            }
        });
        let classes: Option<TokenStream2> = fsm.classes.map(|c| quote! { .with_classes(#c) });
        let classes_plus: Vec<TokenStream2> =
            fsm.classes_plus.iter().map(ClassEntry::tokens).collect();
        let validator: Option<TokenStream2> = fsm.validator.map(|v| {
            quote! {
                .with_validator(#v)
            }
        });
        // Omitted entirely when there are none, so a spec without buttons
        // expands to exactly what it did before they existed.
        let buttons: Option<TokenStream2> = (!fsm.buttons.is_empty()).then(|| {
            let specs = fsm.buttons.iter().map(ButtonInfo::spec_tokens);
            quote! { .with_buttons(::std::vec![ #(#specs),* ]) }
        });
        let fields: Vec<TokenStream2> = fsm
            .field_specs
            .iter()
            .enumerate()
            .map(|(index, f)| f.builder_calls(&model_type, index))
            .collect();
        let witnesses: Vec<TokenStream2> = fsm
            .field_specs
            .iter()
            .map(|f| probe(&f.path.segments, quote!(__s), 0))
            .collect();
        let type_checks: Vec<TokenStream2> = fsm
            .field_specs
            .iter()
            .enumerate()
            .map(|(index, f)| {
                let path_span = f
                    .path
                    .segments
                    .last()
                    .map_or_else(Span::call_site, spec_path::Segment::span);
                let types = f.body.type_checks(
                    &model_type,
                    &project(&f.path.segments),
                    &f.path.key(),
                    path_span,
                    index,
                );
                let options = option_checks(&f.path.segments, &model_type);
                quote! { #types #options }
            })
            .collect();

        quote! {
            {
                #[allow(unused)]
                fn __paths_exist(__s: &#model_type) {
                    #(#witnesses)*
                }
                #(#type_checks)*

                ::formoxus::form::FormSpec::<#model_type>::new()
                    .with_types(FormoxusTypes::registry())
                #title
                #label_case
                #use_browser_validation
                #live_validation
                #classes
                #(#classes_plus)*
                #validator
                #buttons
                #(#fields)*
            }
        }
    }
}

#[derive(Debug, Default)]
#[allow(clippy::struct_excessive_bools)]
struct FormAttribute {
    title: bool,
    browser_validation: bool,
    live_validation: bool,
    label_case: bool,
    classes: bool,
    classes_plus: bool,
    validator: bool,
    buttons: bool,
    fields: HashSet<String>,
}

impl FormAttribute {
    /// `key_span` is where a form key was written, for the error on its second
    /// use. A field's error uses the field's own path span instead, since a
    /// field may come from a nested block that has no key of its own.
    fn check_duplicate(&mut self, key_span: Span, entry: &Entry) -> Result<()> {
        if self.check_seen_and_set(entry) {
            if let Entry::Field { path, .. } = entry {
                let key = path.key();
                Err(syn::Error::new(
                    path.span(),
                    format!("`{key}` is specified twice — merge the two bodies into one"),
                ))
            } else {
                let name = entry.name();
                Err(syn::Error::new(
                    key_span,
                    format!("`{name}` is given twice"),
                ))
            }
        } else {
            Ok(())
        }
    }

    fn check_seen_and_set(&mut self, entry: &Entry) -> bool {
        let previously_seen = match entry {
            Entry::Title(_) => self.title,
            Entry::LabelCase(_) => self.label_case,
            Entry::BrowserValidation(_) => self.browser_validation,
            Entry::LiveValidation(_) => self.live_validation,
            Entry::Classes(_) => self.classes,
            Entry::ClassesPlus(_) => self.classes_plus,
            Entry::Validator(_) => self.validator,
            Entry::Buttons(_) => self.buttons,
            Entry::Field { path, .. } => {
                let key = path.key();
                self.fields.contains(&key)
            }
        };
        if !previously_seen {
            match entry {
                Entry::Title(_) => self.title = true,
                Entry::LabelCase(_) => self.label_case = true,
                Entry::BrowserValidation(_) => self.browser_validation = true,
                Entry::LiveValidation(_) => self.live_validation = true,
                Entry::Classes(_) => self.classes = true,
                Entry::ClassesPlus(_) => self.classes_plus = true,
                Entry::Validator(_) => self.validator = true,
                Entry::Buttons(_) => self.buttons = true,
                Entry::Field { path, .. } => {
                    let key = path.key();
                    let _ = self.fields.insert(key);
                }
            }
        }
        previously_seen
    }
}

impl Parse for FormSpecInput {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let target: Path = input.parse()?;
        let body;
        braced!(body in input);
        // Each entry with the span of its first token, which for a form key is
        // the key: where a repeat's error should point.
        let parsed =
            Punctuated::<(Span, Entry), Token![,]>::parse_terminated_with(&body, |input| {
                Ok((input.span(), input.parse()?))
            })?;
        let mut entries: Vec<(Span, Entry)> = Vec::new();
        for (span, entry) in parsed {
            match entry {
                Entry::Field { path, body } => {
                    let mut fields = Vec::new();
                    flatten(&path, *body, &mut fields)?;
                    entries.extend(fields.into_iter().map(|field| (span, field)));
                }
                other => entries.push((span, other)),
            }
        }
        // After flattening, so that a path written once flat and once inside a
        // nested block is caught like any other repeat.
        let mut attrs: FormAttribute = FormAttribute::default();
        for (span, e) in &entries {
            attrs.check_duplicate(*span, e)?;
        }
        let entries: Vec<Entry> = entries.into_iter().map(|(_, e)| e).collect();
        check_items_beside_a_widget(&entries)?;
        Ok(FormSpecInput { target, entries })
    }
}

/// What `key[]` may not say when `key` has a widget (`WIDGETS_PLAN.md`
/// decision D). Only a list or set has items, and a list takes no widget, so
/// a widget on `key` beside a `key[]` entry is a set's widget, whichever kind
/// of widget it is. That widget shows the items' choices, so they go on `key`
/// with it, and it renders every item, so a widget on `key[]` would never
/// show. Reported at the `key[]` entry's own key.
fn check_items_beside_a_widget(entries: &[Entry]) -> Result<()> {
    let fields: Vec<(&SpecPath, &FieldBody)> = entries
        .iter()
        .filter_map(|e| match e {
            Entry::Field { path, body } => Some((path, &**body)),
            _ => None,
        })
        .collect();
    for (path, body) in &fields {
        if body.widget.is_none() {
            continue;
        }
        let key = path.key();
        let items = format!("{key}[]");
        let Some((_, items_body)) = fields.iter().find(|(p, _)| p.key() == items) else {
            continue;
        };
        if let Some((choices_key, _)) = &items_body.choices {
            return Err(syn::Error::new(
                choices_key.span(),
                format!(
                    "`{key}` has a widget, which shows these choices: write `choices:` on \
                     `{key}`, beside the widget, not on `{items}`"
                ),
            ));
        }
        if let Some(widget) = &items_body.widget {
            return Err(syn::Error::new(
                widget.name_span(),
                format!(
                    "`{key}`'s widget renders every item, so a widget on `{items}` would never \
                     show: leave one of them out"
                ),
            ));
        }
    }
    Ok(())
}

/// `path => { …keys…, sub => { … } }` as one entry per path that has keys of its
/// own: `path`, if it does, then `path.sub` and so on down.
///
/// A path that ends at a variant names no node, so its body may hold nested
/// entries only. The nested block exists for that case: entering one variant
/// for several of its fields.
fn flatten(path: &SpecPath, mut body: FieldBody, out: &mut Vec<Entry>) -> Result<()> {
    let nested = std::mem::take(&mut body.nested);
    if path.ends_with_variant() {
        if !body.is_empty() {
            return Err(syn::Error::new(
                path.last_span(),
                format!(
                    "`{}` is a variant, which has no node of its own, so its block holds only \
                     fields inside it (`field => {{ … }}`) — a label or widget goes on the \
                     enum field before it",
                    path.key()
                ),
            ));
        }
    } else if !body.is_empty() {
        out.push(Entry::Field {
            path: path.clone(),
            body: Box::new(body),
        });
    }
    for (sub, sub_body) in nested {
        flatten(&sub.under(path)?, sub_body, out)?;
    }
    Ok(())
}

#[derive(Debug)]
pub(crate) enum Entry {
    Title(Expr),
    BrowserValidation(bool),
    /// `live_validation: on | off`, as a `bool`.
    LiveValidation(bool),
    /// The resolved `LabelCase` variant, already looked up — a bad string is a
    /// parse error, so nothing downstream has to handle one.
    LabelCase(Ident),
    Classes(Expr),
    ClassesPlus(Vec<ClassEntry>),
    Validator(Expr),
    /// **Boxed.** `FieldBody` carries up to three `syn::Expr`s, each of which is
    /// ~168 bytes, so inlining it here would make every `Entry` — including a
    /// `BrowserValidation(bool)` — as large as the biggest one.
    Field {
        path: SpecPath,
        body: Box<FieldBody>,
    },
    Buttons(Vec<ButtonInfo>),
}

impl Entry {
    /// `label_case: "Label Case"` — the string is an example of itself.
    fn parse_label_case(input: ParseStream<'_>) -> Result<Self> {
        let _kw: kw::label_case = input.parse()?;
        let _colon: Token![:] = input.parse()?;
        let lit: syn::LitStr = input
            .parse()
            .map_err(|_| input.error("`label_case` takes a string literal, e.g. \"Label Case\""))?;
        let written = lit.value();
        let Some((_, variant)) = LABEL_CASES.iter().find(|(k, _)| *k == written) else {
            // Every valid spelling, listed in full. There are only eleven,
            // and each one shows what it does, so the list IS the
            // documentation — better than naming the ones that are close.
            let all = LABEL_CASES
                .iter()
                .map(|(k, _)| format!("{k:?}"))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(syn::Error::new_spanned(
                &lit,
                format!("unknown label case {written:?} — write one of: {all}"),
            ));
        };
        Ok(Entry::LabelCase(Ident::new(variant, lit.span())))
    }

    fn parse_title(input: ParseStream<'_>) -> Result<Self> {
        let _title: kw::title = input.parse()?;
        let _colon: Token![:] = input.parse()?;
        let expr: Expr = input.parse()?;
        Ok(Entry::Title(expr))
    }

    fn parse_browser_validation(input: ParseStream<'_>) -> Result<Self> {
        let _browser_validation: kw::browser_validation = input.parse()?;
        let _colon: Token![:] = input.parse()?;
        parse_on_off(input, "browser_validation").map(Entry::BrowserValidation)
    }

    fn parse_live_validation(input: ParseStream<'_>) -> Result<Self> {
        let _live_validation: kw::live_validation = input.parse()?;
        let _colon: Token![:] = input.parse()?;
        parse_on_off(input, "live_validation").map(Entry::LiveValidation)
    }

    /// `classes: EXPR` — any expression that is a `Classes`, replacing the
    /// app's whole: `Classes::bare()`, or an app's own `my_classes()`.
    fn parse_classes(input: ParseStream<'_>) -> Result<Self> {
        let _classes: kw::classes = input.parse()?;
        let _colon: Token![:] = input.parse()?;
        let expr: Expr = input.parse()?;
        Ok(Entry::Classes(expr))
    }

    fn parse_validator(input: ParseStream<'_>) -> Result<Self> {
        let _validator: kw::validator = input.parse()?;
        let _color: Token![:] = input.parse()?;
        let expr: Expr = input.parse()?;
        Ok(Entry::Validator(expr))
    }

    fn parse_field(input: ParseStream<'_>) -> Result<Self> {
        let path: SpecPath = input.parse()?;
        path.check_starts_at_a_field()?;
        if !input.peek(syn::token::FatArrow) {
            return Err(input.error("Expected => after a field name"));
        }

        input.parse::<syn::token::FatArrow>()?;
        let body: FieldBody = input.parse()?;
        Ok(Entry::Field {
            path,
            body: Box::new(body),
        })
    }

    /// `buttons: { save: { type: submit, text: "Save" }, … }`
    ///
    /// **Static knowledge only** — which buttons exist, in what order, how each
    /// one renders, and whether it validates first. What a button *does* is
    /// supplied at the render call site instead; `BUTTONS_PLAN.md` §2 records
    /// why that split is forced rather than chosen.
    ///
    /// Source order is display order, so this collects a `Vec` and not a map —
    /// the author's order is the only ordering information there is.
    fn parse_buttons(input: ParseStream<'_>) -> Result<Self> {
        let _buttons: kw::buttons = input.parse()?;
        let _colon: Token![:] = input.parse()?;
        if !input.peek(syn::token::Brace) {
            return Err(input.error("expected a buttons block surrounded by braces"));
        }
        let body;
        let braces = braced!(body in input);

        let mut buttons: Vec<ButtonInfo> = Vec::new();
        while !body.is_empty() {
            let name: Ident = body.parse()?;
            let _colon: Token![:] = body.parse()?;
            // Each name becomes one slot in the generated handler struct, so a
            // repeat is a duplicate field rather than anything an author could
            // have meant by it.
            if buttons.iter().any(|b| b.name == name) {
                return Err(syn::Error::new_spanned(
                    &name,
                    format!("`{name}` is specified twice — merge the two bodies into one"),
                ));
            }
            buttons.push(ButtonInfo::parse_body(name, &body)?);
            if body.peek(Token![,]) {
                body.parse::<Token![,]>()?;
            }
        }

        if buttons.is_empty() {
            return Err(syn::Error::new(braces.span.join(), "empty buttons block"));
        }
        Ok(Entry::Buttons(buttons))
    }

    fn name(&self) -> String {
        let attr_name: &str = match self {
            Entry::Title(_) => "title",
            Entry::BrowserValidation(_) => "browser_validation",
            Entry::LiveValidation(_) => "live_validation",
            Entry::LabelCase(_) => "label_case",
            Entry::Classes(_) => "classes",
            Entry::ClassesPlus(_) => "classes_plus",
            Entry::Validator(_) => "validator",
            Entry::Field { path, .. } => &path.key(),
            Entry::Buttons(_) => "buttons",
        };
        attr_name.to_string()
    }
}

impl Parse for Entry {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        if attribute(input, kw::label_case) {
            Entry::parse_label_case(input)
        } else if attribute(input, kw::title) {
            Entry::parse_title(input)
        } else if attribute(input, kw::browser_validation) {
            Entry::parse_browser_validation(input)
        } else if attribute(input, kw::live_validation) {
            Entry::parse_live_validation(input)
        } else if attribute(input, kw::validator) {
            Entry::parse_validator(input)
        } else if attribute(input, kw::buttons) {
            Entry::parse_buttons(input)
        // `classes` and `classes_plus` are separate keywords, and a
        // `custom_keyword!` matches a whole ident, so neither claims the other.
        } else if attribute(input, kw::classes) {
            Entry::parse_classes(input)
        } else if attribute(input, kw::classes_plus) {
            classes::parse_classes_plus(input)
        // `peek_any`, not `peek(Ident)`: a field may be named with a Rust
        // keyword (`r#type`), and a bare keyword is not an `Ident`. The
        // guards above have already had their say, and each of them needs a
        // following `:`, so nothing an author writes as a field can be
        // swallowed here.
        // `$` too, so that a path written from a variant gets
        // `parse_field`'s message about where a path starts.
        // An identifier and a `:` that none of the guards above took: a field
        // needs `=>`, so this is a form key that does not exist, most likely
        // misspelled. Said as one, rather than as a field missing its `=>`.
        } else if input.peek(Ident::peek_any) && input.peek2(Token![:]) {
            let name = input.fork().call(Ident::parse_any)?;
            Err(syn::Error::new(
                name.span(),
                unknown_form_key(&name.to_string()),
            ))
        } else if input.peek(Ident::peek_any) || input.peek(Token![$]) {
            Entry::parse_field(input)
        } else {
            Err(input.error("expected a form attribute or a field specifier"))
        }
    }
}

/// Is this entry the attribute `kw`, rather than a field whose name happens to
/// be that word?
///
/// A `custom_keyword!` is still an `Ident`, so `title` on its own cannot tell
/// the two apart — and a model with a `title` field is not a corner case, it is
/// most of them. The second token settles it: an attribute is `name:` and a
/// field spec is `name =>`, so a following `:` means attribute and anything
/// else means field.
///
/// **Testing for `:` rather than against `=>`.** The `=>` does not have to be
/// the second token — `title.text => …` and `titles[] => …` are both legal
/// paths rooted at a keyword, with `.` and `[` sitting where the `=>` would be.
/// Only `:` is guaranteed to be in this position, and only for an attribute.
/// Every key a form takes, for [`unknown_form_key`]. Kept beside `Entry`'s
/// parser, which is what has to agree with it; the
/// `every_form_key_is_known` test checks the two match.
const FORM_KEYS: [&str; 8] = [
    "title",
    "label_case",
    "browser_validation",
    "live_validation",
    "classes",
    "classes_plus",
    "validator",
    "buttons",
];

/// The message for `name:` at the form level, where `name` is not a form key:
/// the nearest key if one is close, else every key, since there are only
/// eight, and how a field is written, in case one was meant.
fn unknown_form_key(name: &str) -> String {
    if let Some(near) = FORM_KEYS
        .into_iter()
        .filter(|k| edit_distance(name, k) <= 2)
        .min_by_key(|k| edit_distance(name, k))
    {
        return format!("unknown form key `{name}`. Did you mean `{near}`?");
    }
    let all = FORM_KEYS
        .iter()
        .map(|k| format!("`{k}`"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "unknown form key `{name}`. A form takes {all}; a field is written \
         `{name} => {{ … }}`"
    )
}

/// `on` or `off`, the value of a form-level switch, as `true` or `false`.
/// `key` names the switch in the error.
fn parse_on_off(input: ParseStream<'_>, key: &str) -> Result<bool> {
    if input.peek(kw::on) {
        let _on: kw::on = input.parse()?;
        Ok(true)
    } else if input.peek(kw::off) {
        let _off: kw::off = input.parse()?;
        Ok(false)
    } else {
        Err(input.error(format!("Expected `on` or `off` after `{key}`")))
    }
}

fn attribute<K: syn::parse::Peek>(input: ParseStream<'_>, kw: K) -> bool
where
    K::Token: syn::token::Token,
{
    input.peek(kw) && input.peek2(Token![:])
}

/// `tokens` with every span, inside groups too, set to `span`.
///
/// For the projection in `field_for(|__m: &M| &__m.a.b, …)`. `project` builds
/// it with call-site spans, and when the field's type fails `DefaultField`
/// through another impl (`Option<Shipping>` needs `Shipping`), rustc reports
/// at the closure, whose span then runs from the field to the call site: the
/// whole `form!`. On the field throughout, the caret lands on the field.
pub(crate) fn respan(tokens: TokenStream2, span: Span) -> TokenStream2 {
    tokens
        .into_iter()
        .map(|mut tt| {
            if let proc_macro2::TokenTree::Group(g) = &tt {
                let mut inner = proc_macro2::Group::new(g.delimiter(), respan(g.stream(), span));
                inner.set_span(span);
                tt = proc_macro2::TokenTree::Group(inner);
            } else {
                tt.set_span(span);
            }
            tt
        })
        .collect()
}

impl FieldSpec {
    /// The widget's builder call and the field's node (its `choices:` or
    /// settings), where each goes by the widget's kind (`WidgetFit`): a leaf
    /// widget's before the node, as always, and a set widget's after `set`,
    /// returned third, since `with_set_widget` on a `Vec` needs `set` first.
    /// A widget the field's shape decides goes there too, for symmetry; it is
    /// never beside `set`.
    fn widget_and_node_calls(
        &self,
        model: &Path,
        key: &TokenStream2,
        index: usize,
    ) -> (
        Option<TokenStream2>,
        Option<TokenStream2>,
        Option<TokenStream2>,
    ) {
        let marked_set = self.body.set.is_some();
        let fit = self.body.widget.as_ref().map(|w| w.fit(marked_set));
        let items_key = {
            let items = format!("{}[]", self.path.key());
            quote! { &::formoxus::path::ModelPath::<#model>::__new(#items) }
        };
        let (leaf_widget, set_widget) = match (&self.body.widget, fit) {
            // Beside `field:` the path is one leaf, so its widget is a leaf
            // widget whatever the path's type, a dev's included: `with_widget`'s
            // bound is the check. A set widget by name is refused at the parse.
            (Some(w), Some(_)) if self.body.field.is_some() => {
                let at = w.name_span();
                let w = w.expr();
                (Some(quote_spanned! { at=> .with_widget(#key, #w) }), None)
            }
            (Some(w), Some(WidgetFit::Leaf)) => {
                let w = w.expr();
                (Some(quote! { .with_widget(#key, #w) }), None)
            }
            (Some(w), Some(WidgetFit::Set)) => {
                let w = w.expr();
                (None, Some(quote! { .with_set_widget(#key, #w) }))
            }
            // Spanned on the widget, so a widget of the wrong kind is refused
            // there, not across the whole `form!`.
            (Some(w), Some(WidgetFit::ByShape)) => {
                let at = w.name_span();
                let w = w.expr();
                let is_set = WidgetRef::is_set_const(index);
                (
                    None,
                    // Through a binding spanned on the widget, since the
                    // widget's expression mixes in call-site tokens, and an
                    // argument with mixed spans is reported across `form!`.
                    Some(quote_spanned! { at=>
                        .__then(|__spec| {
                            let __widget = #w;
                            ::formoxus::field_kind::WidgetSlot::<#is_set>::add(__spec, #key, __widget)
                        })
                    }),
                )
            }
            _ => (None, None),
        };
        // Spanned onto the field's path, so a field with no default
        // field (a struct, an enum, a newtype) is reported at
        // `address`, not across the whole `form!`.
        let span = self
            .path
            .segments
            .last()
            .map_or_else(Span::call_site, spec_path::Segment::span);
        let place = respan(project(&self.path.segments), span);
        // At most one constructor: `FieldBody::parse` refuses `choices` beside a
        // validated key, so a field never needs both.
        // A set widget's `choices:` are its items' (decision D), filed under
        // `key[]`, where the set's draft reads them. A widget the shape decides
        // files them through `WidgetSlot`, which picks the field or its items.
        // `field:` refuses `choices:` and every validated key, so it is the
        // one constructor when it is there. Through the path's last `?`, so a
        // field for `Span` fits an `Option<Span>`, and spanned on the field, so
        // a field whose `Value` is not the path's type is reported there.
        if let Some(named) = &self.body.field {
            let at = syn::spanned::Spanned::span(&named.expr);
            let peeled = respan(project_peeled(&self.path.segments), at);
            let field = &named.expr;
            let node = quote_spanned! { at=>
                .with_node(#key, ::formoxus::field_kind::named_field(|__m: &#model| &#peeled, #field))
            };
            return (leaf_widget, Some(node), set_widget);
        }
        let node = match (&self.body.choices, fit) {
            // Through the slot the checks declared, which is `false` on a field
            // that is not a set, where the widget's check reports and this does
            // nothing.
            (Some((_, choices)), Some(WidgetFit::Set)) => {
                let is_set = WidgetRef::is_set_const(index);
                let peeled = respan(project_peeled(&self.path.segments), span);
                Some(quote_spanned! { span=>
                    .__then(|__spec| ::formoxus::field_kind::WidgetSlot::<#is_set>::set_choices::<FormoxusTypes, _, _, _>(
                        __spec, #items_key, |__m: &#model| &#peeled, #choices
                    ))
                })
            }
            (Some((_, choices)), Some(WidgetFit::ByShape)) => {
                let is_set = WidgetRef::is_set_const(index);
                Some(quote_spanned! { span=>
                    .__then(|__spec| ::formoxus::field_kind::WidgetSlot::<#is_set>::choices::<FormoxusTypes, _, _, _>(
                        __spec, #key, #items_key, |__m: &#model| &#place, #choices
                    ))
                })
            }
            (Some((_, choices)), _) => Some(quote_spanned! { span=>
                .with_node(#key, ::formoxus::field_kind::choice_field_for::<FormoxusTypes, _, _, _>(|__m: &#model| &#place, #choices))
            }),
            (None, _) => self.body.settings_tokens(span).map(|set| {
                quote_spanned! { span=>
                    .with_node(#key, ::formoxus::field_kind::field_for::<FormoxusTypes, _, _>(|__m: &#model| &#place, #set))
                }
            }),
        };
        (leaf_widget, node, set_widget)
    }

    /// The `FormSpec` builder calls one field body contributes, in order:
    /// label, widget, choices, the field's settings (`with_node`), the
    /// attributes that only render (`with_attrs`), a list's `adder`, `set`
    /// (`treat_as_set`), `sort_by` and `feedback`.
    /// Each is omitted when the body says nothing about it.
    fn builder_calls(&self, model: &Path, index: usize) -> TokenStream2 {
        // A `ModelPath`, which the builders take (decision H in `PATHS_PLAN.md`).
        // `__new` is hidden because a `ModelPath` must come from a path rustc
        // has checked against the model, and this one has: `form!` checks each
        // field path the way `path!` does.
        let key = self.path.key();
        let key = quote! { &::formoxus::path::ModelPath::<#model>::__new(#key) };
        let label = self
            .body
            .label
            .as_ref()
            .map(|l| quote! { .with_label(#key, &#l) });
        let help_text = self
            .body
            .help_text
            .as_ref()
            .map(|h| quote! { .with_help_text(#key, &#h) });
        let min_items = self
            .body
            .min_items
            .as_ref()
            .map(|(_, n)| quote! { .with_min_items(#key, #n) });
        let max_items = self
            .body
            .max_items
            .as_ref()
            .map(|(_, n)| quote! { .with_max_items(#key, #n) });
        // Through any `?`, so an `Option` field's check takes what it holds,
        // and spanned onto the check, so one over the wrong type is reported
        // there rather than across the whole `form!`.
        let validator = self.body.validator.as_ref().map(|check| {
            let check_span = syn::spanned::Spanned::span(check);
            let place = respan(project_peeled(&self.path.segments), check_span);
            // `&&` and the traits by name, not a glob, since this is spanned
            // as the dev's own code and clippy's `wildcard_imports` would say
            // so: `field_kind::validators` picks the check's parameter type
            // from the field's (`&str` for a `String`).
            let typed = quote_spanned! { check_span=>
                {
                    #[allow(unused_imports)]
                    use ::formoxus::field_kind::validators::{
                        CopyValidator, RefValidator, SliceValidator, StrValidator,
                    };
                    (&&::formoxus::field_kind::validator_for(|__m: &#model| &#place)).validator(#check)
                }
            };
            quote! { .with_field_validator(#key, #typed) }
        });
        let (leaf_widget, node, set_widget) = self.widget_and_node_calls(model, &key, index);
        let attrs = self
            .body
            .attrs_tokens()
            .map(|c| quote! { .with_attrs(#key, #c) });
        // Spanned onto the component's path, so one whose props are not
        // `AddItemProps` is reported where it is named.
        let adder = self.body.adder.as_ref().map(|(_, component)| {
            let ctor = quote_spanned! { syn::spanned::Spanned::span(component)=>
                ::formoxus::widgets::ItemAdder(#component)
            };
            quote! { .with_adder(#key, #ctor) }
        });
        // `set_items_of` infers the item type from the set the projection
        // reaches, through `project_peeled`, since `project` keeps the path's
        // last `?`: `tags?` is the set, not the `Option` around it. Spanned on
        // the key, so a field that is not a set is reported at `sort_by`; the
        // order keeps its own span, so a comparator over the wrong type is
        // reported at the order.
        let items = |key_span: Span| {
            let set = respan(project_peeled(&self.path.segments), key_span);
            quote_spanned! { key_span=>
                ::formoxus::field_kind::set_items_of(|__m: &#model| &#set)
            }
        };
        let sort_by = self.body.sort_by.as_ref().map(|sort_by| {
            let items = items(sort_by.key.span());
            let order = &sort_by.order;
            let name = sort_by.name_tokens();
            quote! { .with_sort_by(#key, #items.sort_by(#order, #name)) }
        });
        // The same builder as `sort_by`'s, so the closure's event type comes
        // from the field and its argument needs no annotation.
        let feedback = self.body.feedback.as_ref().map(|(feedback_key, describe)| {
            let items = items(feedback_key.span());
            // Spanned on the key, so a closure over the wrong item type is
            // reported between `feedback` and the closure, not across `form!`.
            quote_spanned! { feedback_key.span()=>
                .with_feedback(#key, #items.feedback(#describe))
            }
        });
        // Spanned onto the component's path, as `adder`'s is, so one whose
        // props are not `SetItemProps` is reported where it is named.
        let item = self.body.item.as_ref().map(|(_, component)| {
            let ctor = quote_spanned! { syn::spanned::Spanned::span(component)=>
                ::formoxus::widgets::ItemView(#component)
            };
            quote! { .with_item_view(#key, #ctor) }
        });
        // Before `sort_by` and `feedback`, whose run-time checks on a `Vec` ask
        // whether it is already treated as a set.
        let set = self
            .body
            .set
            .as_ref()
            .map(|_| quote! { .treat_as_set(#key) });
        let file = self.body.file_tokens(&key);
        quote! { #label #help_text #leaf_widget #node #attrs #adder #set #set_widget #sort_by #feedback #item #validator #min_items #max_items #file }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::widget::WidgetKind;
    use super::*;
    use googletest::prelude::*;
    use quote::quote;
    use syn::Result;

    pub(crate) fn parse(tokens: TokenStream2) -> Result<FormSpecInput> {
        syn::parse2::<FormSpecInput>(tokens)
    }

    /// Which kind each entry is, in source order — enough to pin the grammar
    /// without requiring `Debug` on everything below `Entry`.
    pub(crate) fn kinds(spec: &FormSpecInput) -> Vec<&'static str> {
        spec.entries
            .iter()
            .map(|e| match e {
                Entry::Title(_) => "title",
                Entry::BrowserValidation(_) => "browser_validation",
                Entry::LiveValidation(_) => "live_validation",
                Entry::LabelCase(_) => "label_case",
                Entry::Classes(_) => "classes",
                Entry::ClassesPlus(_) => "classes_plus",
                Entry::Validator(_) => "validator",
                Entry::Field { .. } => "field",
                Entry::Buttons(_) => "buttons",
            })
            .collect()
    }

    /// Field entries as `("dotted.path", "widget", "label")`, with `""` for an
    /// absent widget or label. The widget is the name as written, or a path's
    /// tokens (`widgets :: Markdown`).
    pub(crate) fn fields(spec: &FormSpecInput) -> Vec<(String, String, String)> {
        spec.entries
            .iter()
            .filter_map(|e| match e {
                Entry::Field { path, body } => Some((
                    path.key(),
                    match body.widget.as_ref().map(|w| &w.kind) {
                        None => String::new(),
                        Some(WidgetKind::Named { name, .. }) => name.to_string(),
                        Some(WidgetKind::Path(w)) => quote!(#w).to_string(),
                    },
                    match &body.label {
                        None => String::new(),
                        Some(expr) => quote!(#expr).to_string(),
                    },
                )),
                _ => None,
            })
            .collect()
    }

    // ── The two real forms ───────────────────────────────────────────────

    #[gtest]
    fn the_login_form_parses() {
        let spec = parse(quote! {
            LoginForm {
                title: "Sign In",
                password => { widget: password },
            }
        })
        .expect("LoginForm should parse");

        expect_that!(kinds(&spec), elements_are![eq(&"title"), eq(&"field")]);
        expect_that!(
            fields(&spec),
            elements_are![eq(&(
                "password".to_string(),
                "password".to_string(),
                String::new()
            ))]
        );
    }

    #[gtest]
    fn the_change_password_form_parses() {
        // The whole surface at once: a title, a validator, three fields, two of
        // them carrying both keys. If entries were being dropped this would be
        // the test that noticed.
        let spec = parse(quote! {
            ChangePasswordForm {
                title: "Change Password",
                validator: check_new_and_confirm_match,
                current_password => { widget: password },
                new_password => { widget: password, label: "New password" },
                confirm_new_password => { widget: password, label: "Confirm new password" },
            }
        })
        .expect("ChangePasswordForm should parse");

        expect_that!(
            kinds(&spec),
            elements_are![
                eq(&"title"),
                eq(&"validator"),
                eq(&"field"),
                eq(&"field"),
                eq(&"field")
            ]
        );
        expect_that!(fields(&spec).len(), eq(3));
    }

    // ── Shapes ───────────────────────────────────────────────────────────

    #[gtest]
    fn a_bare_widget_needs_no_parens() {
        let spec = parse(quote! { Source { notes => { widget: textarea } } }).unwrap();
        expect_that!(
            fields(&spec),
            elements_are![eq(&(
                "notes".to_string(),
                "textarea".to_string(),
                String::new()
            ))]
        );
    }

    #[gtest]
    fn a_label_only_entry_is_legal() {
        // Nothing about a label requires a widget — renaming a field is the
        // commonest customization there is.
        let spec = parse(quote! { Source { url => { label: "Homepage" } } }).unwrap();
        expect_that!(
            fields(&spec),
            elements_are![eq(&(
                "url".to_string(),
                String::new(),
                "\"Homepage\"".to_string()
            ))]
        );
    }

    #[gtest]
    fn a_nested_path_keeps_every_segment() {
        // `expand` needs both halves out of this: the dotted string for the map
        // key and the same idents for `&s.venue.city` in the witness.
        let spec = parse(quote! { Event { venue.city => { label: "City" } } }).unwrap();
        expect_that!(fields(&spec)[0].0, eq("venue.city"));
    }

    #[gtest]
    fn the_target_may_be_a_qualified_path() {
        // A foreign model won't be in scope unqualified, which is the whole
        // second use case — so `Path`, not `Ident`.
        let spec = parse(quote! { models::Source { url => { label: "x" } } }).unwrap();
        let target = &spec.target;
        expect_that!(quote!(#target).to_string(), eq("models :: Source"));
    }

    #[gtest]
    fn trailing_commas_are_allowed_everywhere() {
        let spec = parse(quote! {
            Source {
                title: "Sources",
                notes => { widget: textarea, label: "Notes", },
            }
        })
        .expect("trailing commas in both positions should parse");
        expect_that!(kinds(&spec), elements_are![eq(&"title"), eq(&"field")]);
    }

    #[gtest]
    fn a_spec_may_be_empty() {
        // `form! { T {} }` is the "formization with no customization" case —
        // every struct gets one, so the empty body has to be legal.
        let spec = parse(quote! { Source {} }).expect("an empty spec should parse");
        expect_that!(kinds(&spec), elements_are![]);
    }

    pub(crate) fn err_of(tokens: TokenStream2) -> String {
        parse(tokens).expect_err("should not parse").to_string()
    }

    // ── Entry errors ──────────────────────────────────────────────────────

    #[gtest]
    fn a_missing_fat_arrow_is_rejected() {
        expect_that!(
            err_of(quote! { Source { notes { widget: textarea } } }),
            contains_substring("=>")
        );
    }

    #[gtest]
    fn a_nonsense_entry_is_rejected() {
        expect_that!(err_of(quote! { Source { 42 } }).len(), gt(0));
    }

    // ── Form keys ────────────────────────────────────────────────────────

    #[gtest]
    fn live_validation_takes_on_or_off() {
        for tokens in [
            quote! { Source { live_validation: on } },
            quote! { Source { live_validation: off } },
        ] {
            let spec = parse(tokens).expect("`live_validation:` takes `on` or `off`");
            expect_that!(kinds(&spec), elements_are![eq(&"live_validation")]);
        }
    }

    #[gtest]
    fn live_validation_refuses_anything_but_on_or_off() {
        expect_that!(
            err_of(quote! { Source { live_validation: true } }),
            eq("Expected `on` or `off` after `live_validation`")
        );
    }

    #[gtest]
    fn live_validation_given_twice_is_rejected() {
        expect_that!(
            err_of(quote! { Source { live_validation: on, live_validation: off } }),
            eq("`live_validation` is given twice")
        );
    }

    /// Not taken for the key: `=>` makes it a field, as with `title`.
    #[gtest]
    fn a_field_may_be_named_live_validation() {
        let spec = parse(quote! { Settings { live_validation => { label: "Check as I type" } } })
            .expect("a field named `live_validation` should parse as a field");
        expect_that!(kinds(&spec), elements_are![eq(&"field")]);
    }

    /// A misspelled form key is said to be one, not read as a field missing
    /// its `=>`, which is what it was taken for before.
    #[gtest]
    fn a_misspelled_form_key_suggests_the_nearest() {
        expect_that!(
            err_of(quote! { Source { live_validaton: on } }),
            eq("unknown form key `live_validaton`. Did you mean `live_validation`?")
        );
    }

    /// Nothing close: every key, and how to write a field in case one was
    /// meant.
    #[gtest]
    fn an_unknown_form_key_lists_every_key() {
        expect_that!(
            err_of(quote! { Source { colour: "red" } }),
            eq(
                "unknown form key `colour`. A form takes `title`, `label_case`, \
                `browser_validation`, `live_validation`, `classes`, `classes_plus`, \
                `validator`, `buttons`; a field is written `colour => { … }`"
            )
        );
    }

    /// **`FORM_KEYS` and the parser agree.** Each key, given a value no key
    /// accepts, fails with that key's own error, never "unknown form key".
    /// A key the parser gains without `FORM_KEYS` is the other direction,
    /// which `kinds`'s exhaustive `match` cannot reach: add it to both.
    #[gtest]
    fn every_form_key_is_known() {
        for key in FORM_KEYS {
            let msg = syn::parse_str::<FormSpecInput>(&format!("Source {{ {key}: ! }}"))
                .expect_err("`!` is no key's value")
                .to_string();
            expect_that!(msg, not(contains_substring("unknown form key")), "{key}");
        }
    }

    // ── One entry per path ───────────────────────────────────────────────
    //
    // Two entries naming the same path would silently MERGE rather than
    // conflict: both go through `fields.entry(path).or_default()`, so a second
    // `label` overwrites the first and leaves the widget in place. Nothing
    // downstream can notice, which is why the parser has to.

    #[gtest]
    fn a_repeated_path_is_rejected() {
        let msg = err_of(quote! {
            Source {
                notes => { label: "Notes" },
                notes => { widget: textarea },
            }
        });
        expect_that!(msg, contains_substring("notes"));
        expect_that!(msg, contains_substring("twice"));
    }

    #[gtest]
    fn a_repeated_nested_path_is_rejected() {
        expect_that!(
            err_of(quote! {
                Event {
                    venue.city => { label: "City" },
                    venue.city => { label: "Town" },
                }
            }),
            contains_substring("venue.city")
        );
    }

    #[gtest]
    fn a_repeated_item_selector_is_rejected() {
        // `[]` is part of the key, so the comparison has to be on the rendered
        // key rather than on the idents alone.
        expect_that!(
            err_of(quote! {
                Trip {
                    venues[].city => { label: "City" },
                    venues[].city => { widget: textarea },
                }
            }),
            contains_substring("venues[].city")
        );
    }

    // ── Keyword-named fields ─────────────────────────────────────────────
    //
    // `title`, `validator` and `buttons` are `custom_keyword!`s and therefore
    // also idents, so a model field with one of those names collides with the
    // attribute of the same name. The second token disambiguates: `:` is an
    // attribute, anything else is a field path.

    #[gtest]
    fn a_field_may_be_named_title() {
        // Not a corner case — most models with prose in them have a `title`.
        let spec = parse(quote! { Article { title => { label: "Headline" } } })
            .expect("a field named `title` should parse as a field");
        expect_that!(kinds(&spec), elements_are![eq(&"field")]);
        expect_that!(fields(&spec)[0].0, eq("title"));
    }

    #[gtest]
    fn a_field_may_be_named_validator_or_buttons() {
        let spec = parse(quote! {
            Weird {
                validator => { label: "Validator" },
                buttons => { widget: textarea },
            }
        })
        .expect("fields named after the other two attributes should parse too");
        expect_that!(kinds(&spec), elements_are![eq(&"field"), eq(&"field")]);
    }

    #[gtest]
    fn a_field_may_be_named_classes_or_classes_plus() {
        let spec = parse(quote! {
            Styled {
                classes => { label: "Classes" },
                classes_plus => { widget: textarea },
            }
        })
        .expect("fields named after the class attributes should parse as fields");
        expect_that!(kinds(&spec), elements_are![eq(&"field"), eq(&"field")]);
    }

    #[gtest]
    fn classes_takes_an_expression() {
        let spec = parse(quote! { Styled { classes: ::formoxus::Classes::bare() } })
            .expect("`classes:` takes any expression");
        expect_that!(kinds(&spec), elements_are![eq(&"classes")]);
    }

    /// `classes` must not claim `classes_plus`: a `custom_keyword!` matches a
    /// whole ident.
    #[gtest]
    fn classes_plus_is_its_own_attribute() {
        let spec = parse(quote! { Styled { classes_plus: { button_row: [actions] } } })
            .expect("`classes_plus:` parses as its own attribute");
        expect_that!(kinds(&spec), elements_are![eq(&"classes_plus")]);
    }

    #[gtest]
    fn an_attribute_and_a_field_of_the_same_name_coexist() {
        // The form is titled "Article" and also HAS a title. Nothing about one
        // should consume the other.
        let spec = parse(quote! {
            Article {
                title: "Article",
                title => { label: "Headline" },
            }
        })
        .expect("a `title:` attribute and a `title` field are different entries");
        expect_that!(kinds(&spec), elements_are![eq(&"title"), eq(&"field")]);
        expect_that!(fields(&spec)[0].2, eq("\"Headline\""));
    }

    #[gtest]
    fn a_path_rooted_at_a_keyword_is_a_field() {
        // Why the test is for `:` rather than against `=>`: here the second
        // token is `.`, so "not a fat arrow" would have sent this to
        // `parse_title` and failed on the missing colon.
        let spec = parse(quote! { Page { title.text => { widget: textarea } } })
            .expect("a dotted path rooted at a keyword should parse as a field");
        expect_that!(fields(&spec)[0].0, eq("title.text"));
    }

    #[gtest]
    fn an_item_selector_on_a_keyword_name_is_a_field() {
        // Same hazard with `[` in the second position instead of `.`.
        let spec = parse(quote! { Deck { buttons[].text => { widget: text } } })
            .expect("an item selector rooted at a keyword should parse as a field");
        expect_that!(fields(&spec)[0].0, eq("buttons[].text"));
    }

    #[gtest]
    fn a_list_and_its_items_are_different_paths() {
        // The collision that must NOT fire. `answers` is the `ListNode` (its
        // legend) and `answers[]` is every item; naming both in one spec is the
        // normal way to label a list and give its items a widget. A dedup on the
        // idents alone would reject this.
        let spec = parse(quote! {
            Quiz {
                answers => { label: "Answers" },
                answers[] => { widget: textarea },
            }
        })
        .expect("a list and its items are separate targets");
        expect_that!(
            fields(&spec)
                .iter()
                .map(|f| f.0.clone())
                .collect::<Vec<_>>(),
            elements_are![eq("answers"), eq("answers[]")]
        );
    }

    #[gtest]
    fn two_levels_of_the_same_list_are_different_paths() {
        // Likewise `rows[]` vs `rows[].cells[]` — a prefix is not a duplicate.
        let spec = parse(quote! {
            Grid {
                rows[] => { label: "Row" },
                rows[].cells[] => { widget: textarea },
            }
        })
        .expect("an item and an item's field are separate targets");
        expect_that!(fields(&spec).len(), eq(2));
    }

    #[gtest]
    fn a_second_title_is_rejected() {
        expect_that!(
            err_of(quote! { Source { title: "One", title: "Two" } }),
            contains_substring("title")
        );
    }

    #[gtest]
    fn a_second_validator_is_rejected() {
        // The one likelier to be a real mistake: two cross-field checks read as
        // if they would both run, and silently only the second would.
        expect_that!(
            err_of(quote! {
                Source {
                    validator: check_dates,
                    validator: check_urls,
                }
            }),
            contains_substring("validator")
        );
    }
}
