//! `/t/time-limit`: a type of the app's own, `TimeLimit(u32)` held in
//! seconds, typed as `1h15m` through the app's `types!` list
//! (`CUSTOM_FIELDS_PLAN.md` box 7), and sent to a server function.
//!
//! The suite proves the field parses and formats. Only a browser proves the
//! trip: that the text typed reaches a server function, which rebuilds the
//! form from the same `form!` and so reads the same list with nothing
//! installed, and that the server's answer comes back into the inputs in the
//! field's own form.

use anyhow::Result;
use e2e::Session;
use e2e::roles::{submit, textbox};
use playwright_rs::expect;

const PAGE: &str = "/t/time-limit";

#[tokio::test(flavor = "multi_thread")]
#[ignore = "e2e: needs `just e2e` (a served app + a Playwright browser)"]
async fn a_time_typed_as_hours_and_minutes_reaches_the_server_as_seconds() -> Result<()> {
    let s = Session::open(PAGE).await?;
    textbox(&s, "Limit").fill("1h15m", None).await?;
    submit(&s).click(None).await?;
    expect(s.page.locator("#report"))
        .to_have_text("accepted 4500 seconds, grace none")
        .await?;
    expect(s.page.locator("#submitted"))
        .to_contain_text("TimeLimit(\n        4500,\n    )")
        .await?;
    expect(textbox(&s, "Limit")).to_have_value("1h15m").await?;
    expect(textbox(&s, "Grace")).to_have_value("").await?;
    s.close().await
}

/// The server's answer is the model written back out, so a time typed in
/// another form comes back in the field's own, the optional one included.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "e2e: needs `just e2e` (a served app + a Playwright browser)"]
async fn the_server_writes_each_time_back_in_the_fields_own_form() -> Result<()> {
    let s = Session::open(PAGE).await?;
    textbox(&s, "Limit").fill("75m", None).await?;
    textbox(&s, "Grace").fill("60m", None).await?;
    submit(&s).click(None).await?;
    expect(s.page.locator("#report"))
        .to_have_text("accepted 4500 seconds, grace 3600 seconds")
        .await?;
    expect(textbox(&s, "Limit")).to_have_value("1h15m").await?;
    expect(textbox(&s, "Grace")).to_have_value("1h").await?;
    s.close().await
}

/// `90` could be minutes or seconds, so the field refuses it, with its own
/// message, before anything is sent.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "e2e: needs `just e2e` (a served app + a Playwright browser)"]
async fn a_bare_number_is_refused_with_the_fields_own_message() -> Result<()> {
    let s = Session::open(PAGE).await?;
    textbox(&s, "Limit").fill("90", None).await?;
    submit(&s).click(None).await?;
    expect(s.page.locator(".fx-field-error"))
        .to_have_text("Write the time as hours and minutes, like 1h15m, not \"90\".")
        .await?;
    expect(s.page.locator("#submitted"))
        .to_have_text("")
        .await?;
    expect(s.page.locator("#report")).to_have_text("").await?;
    s.close().await
}
