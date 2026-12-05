//! `/t/login` and `/t/login-novalidate`: `cet`'s `Email` and `Password`,
//! built-ins every form reads with nothing listed (`cet`'s `CET_PLAN.md` box 6).
//!
//! The suite proves the markup, the parsing and that a server refuses a bad
//! address (`tests/suite/cet_types.rs`). Only a browser proves that its own
//! check of `type="email"` blocks a bad address, that a password's spaces
//! survive the trip to a server, and that the server's reply empties the
//! password box rather than writing the password back into the page.

use anyhow::Result;
use e2e::Session;
use e2e::roles::{submit, textbox};
use playwright_rs::{Locator, expect};

const EMAIL_MESSAGE: &str = "Enter an email address, like name@example.com.";

/// The password input. It has no ARIA role, so it is found by its type,
/// which is also what this asserts it renders as.
fn password_box(s: &Session) -> Locator {
    s.page.locator("input[type=\"password\"]")
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "e2e: needs `just e2e` (a served app + a Playwright browser)"]
async fn a_bad_address_is_blocked_by_the_browser() -> Result<()> {
    let s = Session::open("/t/login").await?;
    textbox(&s, "Email").fill("nope", None).await?;
    password_box(&s).fill("hunter2", None).await?;
    submit(&s).click(None).await?;
    // Blocked before the handler: nothing validated, nothing sent.
    expect(s.page.locator("#submitted"))
        .to_have_text("")
        .await?;
    expect(s.page.locator("#report")).to_have_text("").await?;
    s.close().await
}

/// With the browser's check off, formoxus refuses the same address with
/// `EmailError`'s message, before anything is sent.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "e2e: needs `just e2e` (a served app + a Playwright browser)"]
async fn formoxus_refuses_a_bad_address_when_the_browser_does_not() -> Result<()> {
    let s = Session::open("/t/login-novalidate").await?;
    textbox(&s, "Email").fill("nope", None).await?;
    password_box(&s).fill("hunter2", None).await?;
    submit(&s).click(None).await?;
    expect(s.page.locator(".fx-field-error"))
        .to_have_text(EMAIL_MESSAGE)
        .await?;
    expect(s.page.locator("#submitted"))
        .to_have_text("")
        .await?;
    expect(s.page.locator("#report")).to_have_text("").await?;
    s.close().await
}

/// The password reaches the server with its spaces (8 characters, not 6),
/// the page's own copy of the model prints it as `Password("***")`, and the
/// server's reply, the model written back out, leaves the address in its box
/// and empties the password's.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "e2e: needs `just e2e` (a served app + a Playwright browser)"]
async fn a_login_reaches_the_server_and_the_password_never_comes_back() -> Result<()> {
    let s = Session::open("/t/login").await?;
    textbox(&s, "Email").fill("ada@example.org", None).await?;
    password_box(&s).fill(" s3cret ", None).await?;
    submit(&s).click(None).await?;
    expect(s.page.locator("#report"))
        .to_have_text("accepted ada@example.org, password of 8 characters")
        .await?;
    expect(s.page.locator("#submitted"))
        .to_contain_text("password: Password(\"***\")")
        .await?;
    expect(s.page.locator("#submitted"))
        .not()
        .to_contain_text("s3cret")
        .await?;
    expect(textbox(&s, "Email"))
        .to_have_value("ada@example.org")
        .await?;
    expect(password_box(&s)).to_have_value("").await?;
    s.close().await
}
