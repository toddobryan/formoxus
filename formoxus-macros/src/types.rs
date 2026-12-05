//! `types! { pub struct AppTypes; include lib::LibTypes; T => newtype V, … }`:
//! one list of a crate's types, known at compile time and carried by each
//! form at run time (`CUSTOM_FIELDS_PLAN.md` decision AB, box 5.9.4).
//!
//! The grammar, after any outer attributes (a doc comment on the list):
//!
//! ```text
//! [vis] struct Name;
//! include krate::List;            // any number, each another crate's `pub` list
//! T => newtype V,                 // T read and written through the list's field for V
//! T => field F,                   // T through F, built with `F::default()`
//! T => field F, widget W,         // and rendered with W, built with `W::default()`
//! replace krate::T => field F,    // an included entry's field, superseded (AF)
//! replace krate::T => widget W,   // its widget alone
//! ```
//!
//! `, widget W` may follow either kind of entry, `replace` included (box 6,
//! decision AX). `W` is spelled as `form!`'s `widget:` spells it, a
//! lowercase built-in name or a path to a widget type, and parsed by the same
//! parser; unlike `widget:` it takes no props (AX.2). A `replace` changes the
//! field, the widget or both, and what it does not name it keeps from the
//! included entry (AY, amended 2026-11-28); a part it keeps is checked against
//! the part it changes. One `replace` line per type.
//!
//! What it writes: the struct; one `FieldFor` impl per entry, per built-in and
//! for `Option<T>`; `registry()`, `overrides()` and `install()`; and, for a
//! `pub` list, the replay macro another crate's `include` calls (AI).
//!
//! **How `include` works: replay.** A proc macro cannot see another crate's
//! macro input, so a `pub` list also writes `__formoxus_replay_<Name>!`, a
//! `macro_rules!` holding its own entries. `include krate::List;` calls
//! `krate::__formoxus_replay_List!`, which adds its entries to an accumulator
//! (`@acc [...]`) and calls `types!` back with the rest of the input, until no
//! `include` is left. The replayed entries are written `$crate::…` by THIS
//! macro, so `$crate` carries the library's span and names the library: from
//! `macro_rules!` it would name formoxus (the probe hit that).

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::parse::{Parse, ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::{
    Attribute, GenericArgument, Ident, LitStr, Path, PathArguments, Token, Type, TypePath,
    Visibility, braced, bracketed, parenthesized,
};

use crate::form::widget::{WidgetKind, WidgetRef, builtin_type, takes_choices};
use formoxus_spec::WidgetName;

/// The built-in types, each with its field. Every list gets a `FieldFor`
/// impl for each, and no list can replace one (decision AF).
/// `is_built_in` in `formoxus/src/type_registry.rs` is the run-time copy;
/// a test pins the two to each other.
///
/// `cet`'s types are written through `::formoxus::__cet`, never `::cet`: the
/// crate this expands in may not depend on `cet` itself (`cet`'s `CET_PLAN.md`
/// decision C).
///
/// **`usize` and `isize` are left out on purpose, not by oversight.** Their
/// width is target-dependent, 32 bits on the wasm client and 64 on the
/// server, so the same field would carry different bounds on each side of the
/// wire, and a value the server accepts could be unparseable in the browser.
/// A form model uses a fixed width (`u32`, `u64`) and converts at the edges.
/// Adding them would compile and look fine; the disagreement only shows up at
/// run time, on one target.
fn built_ins() -> Vec<(&'static str, TokenStream, TokenStream)> {
    let fields = quote!(::formoxus::fields);
    let mut list = vec![
        (
            "String",
            quote!(::std::string::String),
            quote!(#fields::StringField),
        ),
        (
            "bool",
            quote!(::core::primitive::bool),
            quote!(#fields::BoolField),
        ),
    ];
    for n in [
        "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "f32", "f64",
    ] {
        let ident = format_ident!("{n}");
        list.push((
            n,
            quote!(::core::primitive::#ident),
            quote!(#fields::NumberField<::core::primitive::#ident>),
        ));
    }
    for (n, field) in [("Email", "EmailField"), ("Password", "PasswordField")] {
        let ident = format_ident!("{n}");
        let field = format_ident!("{field}");
        list.push((
            n,
            quote!(::formoxus::__cet::#ident),
            quote!(#fields::#field),
        ));
    }
    list
}

/// The built-ins that come from `cet`, by name. A bare `Email` in a list is
/// not one of them, since it may be the dev's own type; `cet::Email` is.
const CET_BUILT_INS: [&str; 2] = ["Email", "Password"];

pub(crate) fn impl_types(input: TokenStream) -> TokenStream {
    match syn::parse2::<Input>(input).and_then(Input::expand) {
        Ok(tokens) => tokens,
        Err(err) => err.to_compile_error(),
    }
}

/// How an entry's field is made.
#[derive(Clone)]
enum How {
    /// `newtype V`: a `Newtype<T, _>` over the list's own field for `V`.
    Newtype(TokenStream),
    /// `field F`: `F::default()`.
    Field(TokenStream),
}

impl How {
    fn parse_after_arrow(input: ParseStream<'_>) -> syn::Result<Self> {
        let kw: Ident = input.parse()?;
        let arg: Type = input.parse()?;
        match kw.to_string().as_str() {
            "newtype" => Ok(How::Newtype(quote!(#arg))),
            "field" => Ok(How::Field(quote!(#arg))),
            _ => Err(syn::Error::new(
                kw.span(),
                "expected `newtype` or `field` after `=>`: `T => newtype String` or `T => field \
                 YourField` (or, on a `replace` line, `widget`)",
            )),
        }
    }

    fn keyword(&self) -> Ident {
        match self {
            How::Newtype(_) => format_ident!("newtype"),
            How::Field(_) => format_ident!("field"),
        }
    }

    fn arg(&self) -> &TokenStream {
        match self {
            How::Newtype(arg) | How::Field(arg) => arg,
        }
    }
}

/// An entry another crate's list replayed into this one: its tokens come
/// `$crate`-qualified, so they are carried as tokens and never re-parsed as
/// types (`$crate` is not a path syn takes apart).
struct Included {
    /// The defining crate's name, as `CARGO_CRATE_NAME` spells it.
    krate: String,
    /// The type's path from that crate's root, `Stamp` or `a::Stamp`, which a
    /// `replace krate::a::Stamp` is matched against.
    path: String,
    ty: TokenStream,
    how: How,
    /// The entry's widget's type, `$crate`-qualified or a full path to a
    /// built-in, if it has one.
    widget: Option<TokenStream>,
}

impl Included {
    /// The widget as a message names it: a built-in by the name the library
    /// wrote (`select`, not the `Select` its replay carries), any other by
    /// its type's last segment.
    fn widget_written(&self) -> String {
        let written = self.widget.as_ref().map(ToString::to_string);
        if let Some(built_in) = WidgetName::ALL
            .iter()
            .find(|w| Some(builtin_type(**w).to_string()) == written)
        {
            return built_in.form_name().to_string();
        }
        self.widget
            .clone()
            .into_iter()
            .flatten()
            .filter_map(|tt| match tt {
                proc_macro2::TokenTree::Ident(ident) => Some(ident.to_string()),
                _ => None,
            })
            .last()
            .unwrap_or_default()
    }

    /// The replay's form of this entry, as [`Parse`] reads it back.
    fn replayed(&self) -> TokenStream {
        let (krate, path, ty) = (&self.krate, &self.path, &self.ty);
        let (kw, arg) = (self.how.keyword(), self.how.arg());
        let widget = self.widget.iter();
        quote!((#krate #path { #ty } #kw { #arg } #(widget { #widget })*),)
    }
}

impl Parse for Included {
    /// `("krate" "path" { ty } newtype { V } widget { W })`, as `replay_macro`
    /// writes it; the `widget { W }` only for an entry with a widget.
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let content;
        parenthesized!(content in input);
        let krate: LitStr = content.parse()?;
        let path: LitStr = content.parse()?;
        let ty;
        braced!(ty in content);
        let ty: TokenStream = ty.parse()?;
        let kw: Ident = content.parse()?;
        let arg;
        braced!(arg in content);
        let arg: TokenStream = arg.parse()?;
        let how = if kw == "newtype" {
            How::Newtype(arg)
        } else {
            How::Field(arg)
        };
        let widget = if content.is_empty() {
            None
        } else {
            content.parse::<Ident>()?;
            let widget;
            braced!(widget in content);
            Some(widget.parse::<TokenStream>()?)
        };
        Ok(Included {
            krate: krate.value(),
            path: path.value(),
            ty,
            how,
            widget,
        })
    }
}

/// One line of the dev's own list.
struct Entry {
    replace: bool,
    ty: Type,
    /// `None` only on a `replace` that changes the widget alone,
    /// `replace krate::T => widget W` (decision AY, amended).
    how: Option<How>,
    /// `, widget W`, if written: the type's widget in every form that reads
    /// this list, unless a path names its own (decision AX).
    widget: Option<WidgetRef>,
}

/// `, widget W` after an entry's field part, if that is what comes next.
///
/// `widget` is a keyword here only when it is followed by neither `=>` nor
/// `::`, the way `replace` is a keyword only when `=>` does not follow it:
/// `, widget => …` would be an entry for a type named `widget`, and `,
/// widget::Thing => …` one for a type in a module of that name. The cost is
/// that a widget path written with a leading `::` (`widget ::krate::W`) is
/// read as the second; written without one, it is not.
fn parse_widget(input: ParseStream<'_>) -> syn::Result<Option<WidgetRef>> {
    let fork = input.fork();
    let is_widget = fork.parse::<Token![,]>().is_ok()
        && fork.parse::<Ident>().is_ok_and(|i| i == "widget")
        && !fork.peek(Token![=>])
        && !fork.peek(Token![::]);
    if !is_widget {
        return Ok(None);
    }
    input.parse::<Token![,]>()?;
    input.parse::<Ident>()?;
    widget_after_keyword(input).map(Some)
}

/// The `W` of `widget W`, with what an entry's widget cannot be refused: props
/// (AX.2) and a widget that renders a whole set.
fn widget_after_keyword(input: ParseStream<'_>) -> syn::Result<WidgetRef> {
    let widget: WidgetRef = input.parse()?;
    if let Some(first) = widget.props.first() {
        return Err(syn::Error::new_spanned(
            &first.member,
            format!(
                "a `types!` entry names a widget type and takes no props, since every form \
                 builds it with `Default`. For a `{0}` set up differently, declare a widget \
                 type of your own whose `Default` is that, and name it here",
                widget.written()
            ),
        ));
    }
    if let WidgetKind::Named {
        name,
        widget: built_in,
    } = &widget.kind
        && built_in.renders_a_set()
    {
        return Err(syn::Error::new(
            name.span(),
            format!(
                "`{name}` renders a whole set, and a `types!` entry's widget renders one \
                 value of the type. Name `{name}` on the set's path in `form!` instead"
            ),
        ));
    }
    Ok(widget)
}

impl Parse for Entry {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        // `replace` is a keyword only when a type follows it, not `=>`.
        let replace =
            input.fork().parse::<Ident>().is_ok_and(|i| i == "replace") && !input.peek2(Token![=>]);
        if replace {
            input.parse::<Ident>()?;
        }
        let ty: Type = input.parse()?;
        // A plain tuple has no name to list or to write a field for (decision
        // AP.1); a unit `()` is not a tuple anyone would list either.
        if let Type::Tuple(tuple) = &ty {
            let example = tuple
                .elems
                .iter()
                .map(|part| quote!(#part).to_string().replace(' ', ""))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(syn::Error::new_spanned(
                &ty,
                format!(
                    "a plain tuple cannot be listed: it has no name for the list or a field to \
                     name. Declare a tuple struct, `struct Point({example});`, use it in the \
                     model, and list that: `Point => field PointField`"
                ),
            ));
        }
        input.parse::<Token![=>]>()?;
        // `replace krate::T => widget W`: the widget alone.
        if input.fork().parse::<Ident>().is_ok_and(|i| i == "widget") {
            let keyword: Ident = input.parse()?;
            if !replace {
                return Err(syn::Error::new(
                    keyword.span(),
                    "a type of your own needs a field as well as a widget: `T => newtype \
                     String, widget W` or `T => field YourField, widget W`. A widget alone \
                     is for a `replace` line, which keeps the included list's field",
                ));
            }
            let widget = widget_after_keyword(input)?;
            return Ok(Entry {
                replace,
                ty,
                how: None,
                widget: Some(widget),
            });
        }
        let how = Some(How::parse_after_arrow(input)?);
        let widget = parse_widget(input)?;
        Ok(Entry {
            replace,
            ty,
            how,
            widget,
        })
    }
}

struct Input {
    included: Vec<Included>,
    attrs: Vec<Attribute>,
    vis: Visibility,
    name: Ident,
    /// The `include`s not yet replayed; the first is the next to call.
    includes: Vec<Path>,
    /// Everything after the `include`s, unparsed while an `include` is left,
    /// since it is handed on to the next replay as it is.
    rest: TokenStream,
}

impl Parse for Input {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let mut included = Vec::new();
        if input.peek(Token![@]) {
            input.parse::<Token![@]>()?;
            let acc: Ident = input.parse()?;
            if acc != "acc" {
                return Err(syn::Error::new(acc.span(), "expected `@acc`"));
            }
            let content;
            bracketed!(content in input);
            while !content.is_empty() {
                included.push(content.parse::<Included>()?);
                content.parse::<Token![,]>()?;
            }
        }
        let attrs = input.call(Attribute::parse_outer)?;
        let vis: Visibility = input.parse()?;
        input.parse::<Token![struct]>()?;
        let name: Ident = input.parse()?;
        input.parse::<Token![;]>()?;
        let mut pending = Vec::new();
        while input.fork().parse::<Ident>().is_ok_and(|i| i == "include") {
            input.parse::<Ident>()?;
            pending.push(input.parse::<Path>()?);
            input.parse::<Token![;]>()?;
        }
        Ok(Input {
            included,
            attrs,
            vis,
            name,
            includes: pending,
            rest: input.parse()?,
        })
    }
}

/// A path's segments as idents, generic arguments ignored: what a `replace`
/// is matched by.
fn segments(path: &Path) -> Vec<String> {
    path.segments.iter().map(|s| s.ident.to_string()).collect()
}

fn type_path(ty: &Type) -> Option<&Path> {
    match ty {
        Type::Path(TypePath {
            qself: None, path, ..
        }) => Some(path),
        _ => None,
    }
}

/// The built-in a type names, if any: `String`, `std::string::String`, `u8`,
/// `cet::Email`. A dev's own `crate::String` is not one.
///
/// `cet`'s types count only when written with `cet` in front (`cet::Email`,
/// `::cet::Email`, `formoxus::__cet::Email`): a bare `Email` may be the dev's
/// own, and if it is `cet`'s after all, the list's second `FieldFor<Email>`
/// impl is rustc's conflicting-impls error.
fn built_in_named(ty: &Type) -> Option<&'static str> {
    let path = type_path(ty)?;
    let last = path.segments.last()?;
    if !matches!(last.arguments, PathArguments::None) {
        return None;
    }
    let name = last.ident.to_string();
    let segments: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
    let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
    let is_cet = CET_BUILT_INS.contains(&name.as_str());
    let from_cet = matches!(segments.as_slice(), ["cet", _] | ["formoxus", "__cet", _]);
    if is_cet != from_cet {
        return None;
    }
    if !is_cet && segments.len() > 1 && !matches!(segments[0], "std" | "core" | "alloc") {
        return None;
    }
    built_ins()
        .into_iter()
        .map(|(n, _, _)| n)
        .find(|n| *n == name)
}

/// `ty`, written so it resolves from another crate that replays it: a root
/// name or a `crate::…` path becomes `$crate::…`, an absolute `::krate::…`
/// path stays, and a built-in becomes its full path. Anything else is
/// refused: from inside the macro there is no telling whether `models::X`
/// names a module of this crate or another crate.
fn replayable(ty: &Type) -> syn::Result<TokenStream> {
    if let Some(name) = built_in_named(ty) {
        let (_, full, _) = built_ins()
            .into_iter()
            .find(|(n, _, _)| *n == name)
            .expect("just found");
        return Ok(full);
    }
    let Some(path) = type_path(ty) else {
        return Err(syn::Error::new_spanned(
            ty,
            "a `pub` list's entries are replayed into the crates that include it, so each must \
             be a named type",
        ));
    };
    let mut out = TokenStream::new();
    let mut segments = path.segments.iter().peekable();
    if path.leading_colon.is_some() {
        out.extend(quote!(::));
    } else if path.segments.len() == 1 {
        out.extend(quote!($crate::));
    } else if path.segments[0].ident == "crate" {
        segments.next();
        out.extend(quote!($crate::));
    } else {
        return Err(syn::Error::new_spanned(
            ty,
            "a `pub` list's entries are replayed into the crates that include it: write a name \
             at this crate's root (`pub use` it there), `crate::…`, or `::other_crate::…`",
        ));
    }
    let mut first = true;
    for segment in segments {
        if !first {
            out.extend(quote!(::));
        }
        first = false;
        let ident = &segment.ident;
        out.extend(quote!(#ident));
        if let PathArguments::AngleBracketed(args) = &segment.arguments {
            let mut inner = Vec::new();
            for arg in &args.args {
                match arg {
                    GenericArgument::Type(t) => inner.push(replayable(t)?),
                    other => inner.push(quote!(#other)),
                }
            }
            out.extend(quote!(<#(#inner),*>));
        }
    }
    Ok(out)
}

impl Input {
    fn expand(self) -> syn::Result<TokenStream> {
        if !self.includes.is_empty() {
            return Ok(self.call_next_replay());
        }
        let entries = Punctuated::<Entry, Token![,]>::parse_terminated.parse2(self.rest.clone())?;
        let entries: Vec<Entry> = entries.into_iter().collect();
        self.write_list(&entries)
    }

    /// Hands what has been gathered, and the rest of the input, to the next
    /// `include`'s replay macro.
    fn call_next_replay(&self) -> TokenStream {
        let next = &self.includes[0];
        if next.segments.len() < 2 {
            return syn::Error::new_spanned(
                next,
                "`include` names another crate's list by its crate: `include krate::LibTypes;`. \
                 A list in this crate cannot be included, since a crate cannot reach its own \
                 generated macros by path",
            )
            .to_compile_error();
        }
        let later = &self.includes[1..];
        let krate = &next.segments[0].ident;
        let list = &next.segments.last().expect("checked").ident;
        if krate == "formoxus" && list == "BuiltIns" {
            return syn::Error::new_spanned(
                next,
                "every `types!` list already holds the built-in types, so `BuiltIns` is never \
                 included",
            )
            .to_compile_error();
        }
        let replay = format_ident!("__formoxus_replay_{list}");
        let gathered = self.included.iter().map(Included::replayed);
        let (attrs, vis, name, rest) = (&self.attrs, &self.vis, &self.name, &self.rest);
        quote! {
            ::#krate::#replay! {
                @acc [ #(#gathered)* ]
                #(#attrs)* #vis struct #name;
                #( include #later; )*
                #rest
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn write_list(&self, entries: &[Entry]) -> syn::Result<TokenStream> {
        let name = &self.name;
        let field_for = quote!(::formoxus::type_registry::FieldFor);
        let registry = quote!(::formoxus::type_registry::TypeRegistry);
        let field = quote!(::formoxus::field::Field);

        // AF: built-ins read the same everywhere.
        for entry in entries {
            if let Some(built_in) = built_in_named(&entry.ty) {
                return Err(syn::Error::new_spanned(
                    &entry.ty,
                    format!(
                        "`{built_in}` is built in and reads the same in every form, so no list \
                         can give it a field. For a `{built_in}` that reads differently, \
                         declare a type of your own (`struct Shouty({built_in});`) and list that",
                        // `cet::Email`, as the dev wrote it, not the bare name.
                        built_in = if CET_BUILT_INS.contains(&built_in) {
                            format!("cet::{built_in}")
                        } else {
                            built_in.to_string()
                        },
                    ),
                ));
            }
        }

        // Each `replace`, matched to the included entry it supersedes: its
        // field, its widget, or both (decision AY, amended).
        let mut superseded = vec![false; self.included.len()];
        let mut widget_superseded = vec![false; self.included.len()];
        let mut replaced_already = vec![false; self.included.len()];
        let mut kind_checks = Vec::new();
        for entry in entries.iter().filter(|e| e.replace) {
            let segs = type_path(&entry.ty).map(segments).unwrap_or_default();
            let found = segs.split_first().and_then(|(krate, rest)| {
                let path = rest.join("::");
                self.included
                    .iter()
                    .position(|inc| inc.krate == *krate && inc.path == path)
            });
            let Some(at) = found else {
                return Err(syn::Error::new_spanned(
                    &entry.ty,
                    "`replace` supersedes an entry of an included list, named by its crate path \
                     (`replace their_crate::Badge => …`), and no included list has this type. \
                     To give a type of your own its field, list it without `replace`",
                ));
            };
            if replaced_already[at] {
                let ty = &entry.ty;
                let type_name = quote!(#ty).to_string().replace(' ', "");
                return Err(syn::Error::new_spanned(
                    ty,
                    format!(
                        "`{type_name}` is already replaced above, and a type gets one `replace` \
                         line: to change its field and its widget, write both on one line, \
                         `replace {type_name} => field YourField, widget YourWidget`"
                    ),
                ));
            }
            replaced_already[at] = true;
            widget_superseded[at] = entry.widget.is_some();
            let ty = &entry.ty;
            let Some(_) = &entry.how else {
                // The widget alone: the included field stays, and the widget
                // is checked against it below.
                continue;
            };
            superseded[at] = true;
            // A new field under the included list's widget: allowed, as long
            // as the widget can render it (AY, amended). The kind check below
            // keeps the `KIND`, so this fails only where the widget took the
            // included field through its choices, and the new field has none.
            if let (Some(theirs), None) = (&self.included[at].widget, &entry.widget) {
                let written = self.included[at].widget_written();
                let type_name = quote!(#ty).to_string().replace(' ', "");
                let message = format!(
                    "`{type_name}`'s widget in the included list, `{written}`, cannot render the \
                     field this `replace` gives it. Replace the widget too, on the same line: \
                     `replace {type_name} => field YourField, widget YourWidget`"
                );
                let theirs_field = quote!(<#name as #field_for<#ty>>::Field);
                kind_checks.push(quote_spanned! { type_path(ty).and_then(|p| p.segments.last()).map_or_else(Span::call_site, |s| s.ident.span())=>
                    #[allow(clippy::assertions_on_constants)]
                    const _: () = ::core::assert!(
                        <#theirs as ::formoxus::widgets::LeafWidget>::ACCEPTS
                            .contains(<#theirs_field as #field>::KIND)
                            || (<#theirs as ::formoxus::widgets::LeafWidget>::TAKES_CHOICES
                                && <#theirs_field as #field>::HAS_CHOICES),
                        #message
                    );
                });
            }
            // AB.8: the included list's forms render the type with a widget
            // for its kind; a replacement of another kind is a mistake.
            let ty = &entry.ty;
            let theirs = match &self.included[at].how {
                How::Field(f) => quote!(<#f as #field>::KIND),
                How::Newtype(v) => quote!(<<#name as #field_for<#v>>::Field as #field>::KIND),
            };
            kind_checks.push(quote! {
                const _: () = ::core::assert!(
                    <<#name as #field_for<#ty>>::Field as #field>::KIND as u8 == #theirs as u8,
                    "a `replace` must keep the kind of field the included list gave the type: \
                     that list's forms render it with a widget for that kind",
                );
            });
        }

        // AM: each widget can render its entry's field, judged by the
        // field the list gives the type (for a `newtype` entry, the inner
        // field's `KIND`), so it fires under `cargo check`. On a `replace`
        // line it is also AB.8's widget check: the kind check above keeps the
        // replacement's `KIND` the included field's, so one check covers both.
        let mut widget_checks = Vec::new();
        let mut widget_registrations = Vec::new();
        let mut widget_overrides = Vec::new();
        // `(type, widget type)` for every type the list gives a widget,
        // whichever line gave it: what `WIDGETS` holds (decision BA).
        let mut widget_rows = Vec::new();
        for entry in entries {
            let Some(widget) = &entry.widget else {
                continue;
            };
            let ty = &entry.ty;
            let w = widget.type_tokens();
            let written = widget.written();
            let type_name = quote!(#ty).to_string().replace(' ', "");
            // The choices half only where it can be the answer, as in
            // `form!`'s `named_field_checks`.
            let no_choices = match &widget.kind {
                WidgetKind::Named { widget, .. } if takes_choices(*widget) => {
                    format!(", and it offers no choices for `{written}` to take")
                }
                WidgetKind::Named { .. } => String::new(),
                WidgetKind::Path(_) => {
                    ", and it offers no choices for one that takes them".to_string()
                }
            };
            let message = format!(
                "`{type_name}`'s widget, `{written}`, cannot render its field: the field's \
                 `KIND` is not one `{written}` accepts{no_choices}. Name a widget that renders \
                 what the field reads, or give `{type_name}` a field that reads what \
                 `{written}` renders"
            );
            let entry_field = quote!(<#name as #field_for<#ty>>::Field);
            widget_checks.push(quote_spanned! { widget.name_span()=>
                #[allow(clippy::assertions_on_constants)]
                const _: () = ::core::assert!(
                    <#w as ::formoxus::widgets::LeafWidget>::ACCEPTS
                        .contains(<#entry_field as #field>::KIND)
                        || (<#w as ::formoxus::widgets::LeafWidget>::TAKES_CHOICES
                            && <#entry_field as #field>::HAS_CHOICES),
                    #message
                );
            });
            widget_rows.push((quote!(#ty), w.clone()));
            let expr = widget.expr();
            let registration = quote!(.widget_for::<#ty>(#expr));
            if entry.replace {
                widget_overrides.push(registration.clone());
            }
            widget_registrations.push(registration);
        }

        // AB.4.4: a type an included list has needs `replace`, not a second
        // entry. Caught here when the entry spells the crate path; an
        // imported name slips through to rustc's E0119.
        for entry in entries.iter().filter(|e| !e.replace) {
            let segs = type_path(&entry.ty).map(segments).unwrap_or_default();
            if let Some((krate, rest)) = segs.split_first() {
                let path = rest.join("::");
                if self
                    .included
                    .iter()
                    .any(|inc| inc.krate == *krate && inc.path == path)
                {
                    return Err(syn::Error::new_spanned(
                        &entry.ty,
                        "an included list already has this type: write `replace` to give it \
                         another field",
                    ));
                }
            }
        }

        let impl_for = |ty: &TokenStream, how: &How| match how {
            How::Field(f) => quote! {
                impl #field_for<#ty> for #name {
                    type Settings = #f;
                    type Field = #f;
                    fn build(settings: #f) -> #f {
                        settings
                    }
                }
            },
            How::Newtype(v) => quote! {
                impl #field_for<#ty> for #name {
                    type Settings = <#name as #field_for<#v>>::Settings;
                    type Field =
                        ::formoxus::fields::Newtype<#ty, <#name as #field_for<#v>>::Field>;
                    fn build(settings: Self::Settings) -> Self::Field {
                        ::formoxus::fields::Newtype::new(
                            <#name as #field_for<#v>>::build(settings),
                        )
                    }
                }
            },
        };

        let mut impls = Vec::new();
        let mut listed = Vec::new(); // every type the run-time registry holds
        for (_, ty, f) in built_ins() {
            impls.push(impl_for(&ty, &How::Field(f)));
            listed.push(ty);
        }
        let first_own = listed.len(); // `KINDS` leaves out the built-ins
        for ((inc, gone), widget_gone) in self
            .included
            .iter()
            .zip(&superseded)
            .zip(&widget_superseded)
        {
            if !gone {
                impls.push(impl_for(&inc.ty, &inc.how));
                listed.push(inc.ty.clone());
            }
            // An included widget is registered unless a `replace` names
            // another, whether or not it replaced the field.
            if let (Some(widget), false) = (&inc.widget, widget_gone) {
                let ty = &inc.ty;
                widget_registrations.push(quote! {
                    .widget_for::<#ty>(<#widget as ::core::default::Default>::default())
                });
                widget_rows.push((ty.clone(), widget.clone()));
            }
        }
        let mut replaced = Vec::new();
        for entry in entries {
            let Some(how) = &entry.how else {
                continue;
            };
            let ty = &entry.ty;
            let ty = quote!(#ty);
            impls.push(impl_for(&ty, how));
            listed.push(ty.clone());
            if entry.replace {
                replaced.push(ty);
            }
        }

        let replay = self.replay_macro(entries)?;
        let (attrs, vis) = (&self.attrs, &self.vis);
        // Built-ins through the hidden `__built_in`, since `field_for`
        // refuses them (AF.1); everything else through `field_for`, with its
        // checks.
        let build = |ty: &TokenStream| quote!(.field_for(<#name as #field_for<#ty>>::build(::core::default::Default::default())));
        let built_in = |ty: &TokenStream| quote!(.__built_in(<#name as #field_for<#ty>>::build(::core::default::Default::default())));
        let registrations = listed[..first_own]
            .iter()
            .map(built_in)
            .chain(listed[first_own..].iter().map(build));
        let overrides = replaced.iter().map(build);
        // The built-ins are judged by shape, which already knows them.
        let kinds = listed[first_own..].iter().map(|ty| {
            quote! {
                (
                    <#ty as ::formoxus::facet::Facet<'static>>::SHAPE,
                    <<#name as #field_for<#ty>>::Field as #field>::KIND,
                )
            }
        });
        // What `form!` judges each path's list widget by, as data, since a
        // const fn cannot ask a trait (decision BA).
        let widgets = widget_rows.iter().map(|(ty, w)| {
            let leaf = quote!(<#w as ::formoxus::widgets::LeafWidget>);
            quote! {
                (
                    <#ty as ::formoxus::facet::Facet<'static>>::SHAPE,
                    #leaf::ACCEPTS,
                    #leaf::ACCEPTS_OPTIONAL,
                    #leaf::TAKES_CHOICES,
                )
            }
        });
        Ok(quote! {
            #(#attrs)*
            #vis struct #name;

            #(#impls)*

            impl<T> #field_for<::core::option::Option<T>> for #name
            where
                #name: #field_for<T>,
            {
                type Settings = <#name as #field_for<T>>::Settings;
                type Field = <#name as #field_for<T>>::Field;
                fn build(settings: Self::Settings) -> Self::Field {
                    <#name as #field_for<T>>::build(settings)
                }
            }

            #(#kind_checks)*

            #(#widget_checks)*

            impl ::formoxus::type_registry::TypeKinds for #name {
                const KINDS: &'static [(
                    &'static ::formoxus::facet::Shape,
                    ::formoxus::attrs::FieldType,
                )] = &[#(#kinds),*];
                const WIDGETS: &'static [(
                    &'static ::formoxus::facet::Shape,
                    ::formoxus::attrs::FieldTypeSet,
                    bool,
                    bool,
                )] = &[#(#widgets),*];
            }

            #[allow(dead_code)]
            impl #name {
                /// Every type this list holds, built-ins included: the
                /// run-time registry each of its forms carries.
                #[must_use]
                pub fn registry() -> &'static #registry {
                    static REGISTRY: ::std::sync::LazyLock<#registry> =
                        ::std::sync::LazyLock::new(|| {
                            #registry::new() #(#registrations)* #(#widget_registrations)*
                        });
                    &REGISTRY
                }

                /// This list's `replace` lines and nothing else: what
                /// `install` installs (decision AF).
                #[must_use]
                pub fn overrides() -> #registry {
                    #registry::new() #(#overrides)* #(#widget_overrides)*
                }

                /// Installs [`overrides`](Self::overrides) for the process.
                pub fn install() {
                    #registry::install(Self::overrides());
                }
            }

            #replay
        })
    }

    /// For a `pub` list, the macro another crate's `include` calls: it adds
    /// this list's own entries (not its `replace`s or what it included,
    /// decision AF.2) to the accumulator and calls `types!` back.
    fn replay_macro(&self, entries: &[Entry]) -> syn::Result<TokenStream> {
        let krate = std::env::var("CARGO_CRATE_NAME").unwrap_or_default();
        // `BuiltIns` is `pub` for the prelude, but nothing includes it: every
        // list holds the built-ins already, and `call_next_replay` refuses it.
        let built_ins = krate == "formoxus" && self.name == "BuiltIns";
        if !matches!(self.vis, Visibility::Public(_)) || built_ins {
            return Ok(TokenStream::new());
        }
        let mut items = Vec::new();
        for entry in entries.iter().filter(|e| !e.replace) {
            let path = type_path(&entry.ty)
                .map(|p| {
                    let segs = segments(p);
                    let from = usize::from(segs.first().is_some_and(|s| s == "crate"));
                    segs[from..].join("::")
                })
                .unwrap_or_default();
            let how = entry
                .how
                .as_ref()
                .expect("only a `replace` line has no field, and those are not replayed");
            let ty = replayable(&entry.ty)?;
            let arg: Type = syn::parse2(how.arg().clone())?;
            let arg = replayable(&arg)?;
            let kw = how.keyword();
            // The widget's full path, so it resolves in the crate that
            // includes this list (6.2.1): a built-in's is already absolute.
            let widget = match &entry.widget {
                Some(widget) => {
                    let widget: Type = syn::parse2(widget.type_tokens())?;
                    let widget = replayable(&widget)?;
                    quote!(widget { #widget })
                }
                None => TokenStream::new(),
            };
            items.push(quote!((#krate #path { #ty } #kw { #arg } #widget),));
        }
        let replay = format_ident!("__formoxus_replay_{}", self.name);
        let acc = Ident::new("acc", Span::call_site());
        let rest = Ident::new("rest", Span::call_site());
        Ok(quote! {
            #[doc(hidden)]
            #[macro_export]
            macro_rules! #replay {
                (@acc [$($#acc:tt)*] $($#rest:tt)*) => {
                    ::formoxus::types! { @acc [$($#acc)* #(#items)*] $($#rest)* }
                };
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use googletest::prelude::*;

    fn entries(tokens: TokenStream) -> Vec<Entry> {
        Punctuated::<Entry, Token![,]>::parse_terminated
            .parse2(tokens)
            .expect("parses")
            .into_iter()
            .collect()
    }

    #[gtest]
    fn a_widget_clause_belongs_to_the_entry_before_it() {
        let parsed = entries(quote! {
            Note => newtype String, widget textarea,
            Topic => field TopicField,
        });
        expect_that!(parsed.len(), eq(2));
        expect_that!(
            parsed[0].widget.as_ref().map(WidgetRef::written),
            some(eq("textarea"))
        );
        expect_that!(parsed[1].widget.is_none(), eq(true));
    }

    /// `widget` followed by `=>` or `::` starts the next entry: a type named
    /// `widget`, or one in a module of that name.
    #[gtest]
    fn widget_before_an_arrow_or_a_path_is_the_next_entrys_type() {
        let parsed = entries(quote! {
            Note => newtype String,
            widget::Thing => field ThingField,
            Topic => field TopicField,
            widget => field OddField,
        });
        expect_that!(parsed.len(), eq(4));
        expect_that!(parsed.iter().all(|e| e.widget.is_none()), eq(true));
    }

    /// `replace krate::T => widget W` changes the widget alone (AY,
    /// amended): no field part, and the next entry still parses.
    #[gtest]
    fn a_replace_may_name_a_widget_alone() {
        let parsed = entries(quote! {
            replace lib::Stamp => widget textarea,
            Topic => field TopicField,
        });
        expect_that!(parsed.len(), eq(2));
        expect_that!(parsed[0].how.is_none(), eq(true));
        expect_that!(
            parsed[0].widget.as_ref().map(WidgetRef::written),
            some(eq("textarea"))
        );
    }

    #[gtest]
    fn a_path_widget_is_taken_as_written() {
        let parsed = entries(quote! {
            Note => newtype String, widget ui::NoteWidget,
        });
        expect_that!(
            parsed[0].widget.as_ref().map(WidgetRef::written),
            some(eq("NoteWidget"))
        );
    }
}
