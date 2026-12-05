//! The proc macros behind `cet`'s model constraints.
//!
//! A dev never calls these. `cet`'s `__attr!`, which facet's derive calls
//! for every `#[facet(cet::…)]` key, calls them through `cet`'s hidden
//! re-exports. They exist because `__attr!` has to be a `macro_rules!` (the
//! derive calls it by name), and a `macro_rules!` can match tokens but not
//! run code or choose a span:
//!
//! 1. [`__pattern!`](macro@__pattern) checks a `pattern`'s regular
//!    expression while the model compiles, as `form!` does for its own
//!    `pattern:`.
//! 2. [`__error!`](macro@__error) puts a compile error on the token that
//!    caused it. A `compile_error!` written in `__attr!` itself points at
//!    `#[derive(Facet)]`, which says nothing about which key is wrong.
//!
//! A proc macro must be a crate of its own, which is why this is not part of
//! `cet`. It uses `proc_macro` alone, without `syn`, so a models crate's
//! build stays small.
//!
//! See `formoxus/MODEL_CONSTRAINTS_PLAN.md`, decision E and box 2.

use proc_macro::{Delimiter, Group, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};

/// A `pattern`'s regular expression, checked: the string literal back,
/// unchanged and with its span, or a compile error at the literal.
///
/// The syntax is HTML's `pattern` attribute's, which is ECMAScript's with
/// the `v` flag. A browser compiles it wrapped as `^(?:…)$`, so that it
/// matches the WHOLE value, and it is checked that way too.
///
/// Called by `cet::__attr!` as `$crate::__pattern!($v)`. A `macro_rules!`
/// hands on a captured `$v:literal` wrapped in a group with no delimiters,
/// which is taken off here.
#[proc_macro]
pub fn __pattern(input: TokenStream) -> TokenStream {
    let tokens = without_invisible_groups(input);
    let literal = match tokens.as_slice() {
        [TokenTree::Literal(literal)] => literal.clone(),
        [first, ..] => return compile_error(first.span(), NOT_A_STRING),
        [] => return compile_error(Span::call_site(), NOT_A_STRING),
    };
    let Ok(text) = litrs::StringLit::try_from(&literal) else {
        return compile_error(literal.span(), NOT_A_STRING);
    };
    match pattern_error(text.value()) {
        None => TokenTree::Literal(literal).into(),
        Some(message) => compile_error(literal.span(), &message),
    }
}

/// `__error!(token "message")`: a compile error saying `message`, at
/// `token`'s span.
///
/// `cet::__attr!` passes the token at fault: the key for an unknown key or a
/// key on a type, the value for a value given to a flag, the value for a
/// `pattern` that is not a literal. Only the first token's span is used, so
/// an expression of several tokens points at its first.
#[proc_macro]
pub fn __error(input: TokenStream) -> TokenStream {
    let tokens = without_invisible_groups(input);
    let message = match tokens.last() {
        Some(TokenTree::Literal(literal)) => litrs::StringLit::try_from(literal)
            .ok()
            .map(|s| s.value().to_string()),
        _ => None,
    };
    match (tokens.first(), message) {
        (Some(token), Some(message)) if tokens.len() >= 2 => compile_error(token.span(), &message),
        _ => compile_error(
            Span::call_site(),
            "cet's `__error!` takes a token and a string literal",
        ),
    }
}

/// What `__pattern!` says for anything but one string literal.
const NOT_A_STRING: &str =
    "`cet::pattern` takes a string literal, so that it can be checked when the model compiles";

/// Why `pattern` is not a valid `pattern` attribute, or `None` if it is.
///
/// The same check, and the same words, as `form!`'s `checked_pattern` in
/// `formoxus-macros`, so a pattern means one thing on a model and in a form.
fn pattern_error(pattern: &str) -> Option<String> {
    regress::Regex::with_flags(pattern, "v")
        .and_then(|_| regress::Regex::with_flags(&format!("^(?:{pattern})$"), "v"))
        .err()
        .map(|e| format!("`pattern` is not a valid regular expression: {e}"))
}

/// The tokens with every top-level group that has no delimiters opened up.
/// Such a group is how a `macro_rules!` passes on a captured fragment
/// (`$v:literal`, `$v:expr`), and it is not something a caller wrote.
fn without_invisible_groups(input: TokenStream) -> Vec<TokenTree> {
    input
        .into_iter()
        .flat_map(|token| match token {
            TokenTree::Group(group) if group.delimiter() == Delimiter::None => {
                without_invisible_groups(group.stream())
            }
            token => vec![token],
        })
        .collect()
}

/// `::core::compile_error!("message")`, every token at `span`, so that the
/// error is reported there.
fn compile_error(span: Span, message: &str) -> TokenStream {
    let path_separator = || -> [TokenTree; 2] {
        let mut first = Punct::new(':', Spacing::Joint);
        let mut second = Punct::new(':', Spacing::Alone);
        first.set_span(span);
        second.set_span(span);
        [first.into(), second.into()]
    };
    let mut bang = Punct::new('!', Spacing::Alone);
    bang.set_span(span);
    let mut text = Literal::string(message);
    text.set_span(span);
    let mut arguments = Group::new(Delimiter::Parenthesis, TokenTree::from(text).into());
    arguments.set_span(span);

    let mut tokens = Vec::with_capacity(8);
    tokens.extend(path_separator());
    tokens.push(Ident::new("core", span).into());
    tokens.extend(path_separator());
    tokens.push(Ident::new("compile_error", span).into());
    tokens.push(bang.into());
    tokens.push(arguments.into());
    tokens.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use googletest::prelude::*;

    use super::pattern_error;

    #[gtest]
    fn a_valid_pattern_has_no_error() {
        expect_that!(pattern_error(r"[a-z]+\d*"), none());
    }

    #[gtest]
    fn an_unclosed_class_is_an_error_in_form_macros_words() {
        expect_that!(
            pattern_error("[a-"),
            some(starts_with("`pattern` is not a valid regular expression: "))
        );
    }

    /// The `v` flag, as a browser uses: a lone `-` in a class is a syntax
    /// error under `v`, though fine without it.
    #[gtest]
    fn the_v_flag_is_on() {
        expect_that!(pattern_error("[a-]"), some(anything()));
        expect_that!(regress::Regex::new("[a-]").map(|_| ()), ok(eq(&())));
    }
}
