//! `/t/set-of-lists`: a set whose items are lists (`CUSTOM_FIELDS_PLAN.md`
//! decision AQ, 12.4), from the browser's side.
//!
//! The suite proves what such a set shows, that it dedups by value and that
//! it round-trips. Only a browser proves the draft: a list inside the set's
//! adder, with an adder of its own, whose titles are typed one by one and
//! then added as one shelf.
//!
//! Two buttons are named "Add" here, the draft list's and the set's, so each
//! is found by where it sits rather than by its name.

use anyhow::Result;
use e2e::Session;
use e2e::roles::submit;
use playwright_rs::{Locator, expect};

/// The draft shelf's own Add, which adds a title to it.
fn add_title(s: &Session) -> Locator {
    s.page.locator(".fx-set-adder .fx-list .fx-button-add-item")
}

/// The set's Add, which adds the draft shelf to the set.
fn add_shelf(s: &Session) -> Locator {
    s.page.locator(".fx-set-adder > .fx-button-add-item")
}

fn shelves(s: &Session) -> Locator {
    s.page.locator(".fx-set-item")
}

/// Type `titles` into the draft shelf, one new title each, then add it.
async fn add(s: &Session, titles: &[&str]) -> Result<()> {
    for (i, title) in titles.iter().enumerate() {
        add_title(s).click(None).await?;
        let input = s
            .page
            .locator(".fx-set-adder input[type=\"text\"]")
            .nth(i as i32);
        expect(input.clone()).to_be_visible().await?;
        input.fill(title, None).await?;
    }
    add_shelf(s).click(None).await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "e2e: needs `just e2e` (a served app + a Playwright browser)"]
async fn a_shelf_typed_into_the_draft_becomes_one_item_shown_as_its_titles() -> Result<()> {
    let s = Session::open("/t/set-of-lists").await?;
    add(&s, &["a", "c"]).await?;
    expect(shelves(&s)).to_have_count(1).await?;
    expect(shelves(&s).nth(0)).to_contain_text("a, c").await?;
    expect(shelves(&s).nth(0))
        .not()
        .to_contain_text("#0")
        .await?;
    submit(&s).click(None).await?;
    expect(s.page.locator("#submitted"))
        .to_contain_text(r#""a","#)
        .await?;
    expect(s.page.locator("#submitted"))
        .to_contain_text(r#""c","#)
        .await?;
    s.close().await
}

/// The same titles in the same order are the same shelf, refused; the same
/// titles in another order are another list, so another shelf.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "e2e: needs `just e2e` (a served app + a Playwright browser)"]
async fn the_same_titles_in_the_same_order_are_refused_in_another_order_kept() -> Result<()> {
    let s = Session::open("/t/set-of-lists").await?;
    add(&s, &["a", "c"]).await?;
    expect(shelves(&s)).to_have_count(1).await?;
    add(&s, &["a", "c"]).await?;
    expect(s.page.locator(".fx-set-message.fx-invalid"))
        .to_have_text("\"a, c\" is already there.")
        .await?;
    expect(shelves(&s)).to_have_count(1).await?;
    // Refused, so the draft still holds them: swap them, and it is another shelf.
    let titles = s.page.locator(".fx-set-adder input[type=\"text\"]");
    titles.nth(0).fill("c", None).await?;
    titles.nth(1).fill("a", None).await?;
    add_shelf(&s).click(None).await?;
    expect(shelves(&s)).to_have_count(2).await?;
    expect(shelves(&s).nth(1)).to_contain_text("c, a").await?;
    s.close().await
}
