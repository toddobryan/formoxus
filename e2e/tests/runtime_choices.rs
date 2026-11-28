//! `/t/choices-resource` and `/t/choices-server-future`: a question chosen
//! from a list a server function loads at run time, after half a second
//! (`CUSTOM_FIELDS_PLAN.md` 5.7.6). One loads it in the browser with
//! `use_resource`, the other on the server with `use_server_future`; each
//! test runs against both.
//!
//! What only a browser shows: that the form waits for the list rather than
//! building over an empty one, that a pick survives the trip to a submit
//! server function that builds the form from ITS list, and what the user sees
//! when the two lists disagree.

use anyhow::Result;
use e2e::Session;
use e2e::roles::{button, combobox, submit};
use playwright_rs::expect;

const PAGES: [&str; 2] = ["/t/choices-resource", "/t/choices-server-future"];

/// The page, once its list has arrived: the question's `<select>` is there
/// with the server's three options.
async fn open_loaded(path: &str) -> Result<Session> {
    let s = Session::open(path).await?;
    expect(combobox(&s, "Question")).to_be_visible().await?;
    expect(combobox(&s, "Question").locator("option[value^=\"q\"]"))
        .to_have_count(3)
        .await?;
    Ok(s)
}

/// A pick arrives at the server, which accepts it against its own copy of
/// the list.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "e2e: needs `just e2e` (a served app + a Playwright browser)"]
async fn a_question_picked_from_the_loaded_list_is_accepted_by_the_server() -> Result<()> {
    for path in PAGES {
        let s = open_loaded(path).await?;
        combobox(&s, "Question").select_option("q3", None).await?;
        submit(&s).click(None).await?;
        expect(s.page.locator("#report"))
            .to_have_text("accepted q3")
            .await?;
        s.close().await?;
    }
    Ok(())
}

/// The HTML the server sends for `path`, before any script runs: the
/// navigation's own response body.
async fn served_html(s: &Session, path: &str) -> Result<String> {
    let response = s
        .page
        .goto(&format!("{}{path}", e2e::base_url()), None)
        .await?
        .ok_or_else(|| anyhow::anyhow!("navigating to {path} gave no response"))?;
    Ok(String::from_utf8(response.body().await?)?)
}

/// The difference between the hooks, in the HTML the server sends:
/// `use_server_future` waits for the list and draws the options into it, so
/// there is never a loading state to see; `use_resource` sends its loading
/// line and leaves the list to the browser.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "e2e: needs `just e2e` (a served app + a Playwright browser)"]
async fn only_the_server_future_page_arrives_with_its_options() -> Result<()> {
    let s = Session::open("/t/choices-server-future").await?;
    let future_html = served_html(&s, "/t/choices-server-future").await?;
    let resource_html = served_html(&s, "/t/choices-resource").await?;
    anyhow::ensure!(
        future_html.contains(r#"value="q2""#) && !future_html.contains(r#"id="loading""#),
        "the server-future page should arrive with its options:\n{future_html}"
    );
    anyhow::ensure!(
        resource_html.contains(r#"id="loading""#) && !resource_html.contains(r#"value="q2""#),
        "the resource page should arrive loading:\n{resource_html}"
    );
    s.close().await
}

/// A key the list never offered, put into the page by hand as a forged
/// request would: refused, and never sent, because the page's copy of the
/// list refuses it first. The server's refusal of one that does reach it is
/// the next test, and the suite's `a_forged_question_is_refused_by_submission_accept`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "e2e: needs `just e2e` (a served app + a Playwright browser)"]
async fn a_key_the_list_never_offered_is_refused() -> Result<()> {
    for path in PAGES {
        let s = open_loaded(path).await?;
        let select = combobox(&s, "Question");
        select
            .evaluate::<(), ()>("el => el.add(new Option('Ninety-nine', 'q99'))", None)
            .await?;
        select.select_option("q99", None).await?;
        submit(&s).click(None).await?;
        expect(s.page.locator(".fx-field-error"))
            .to_contain_text("not one of the allowed choices")
            .await?;
        expect(s.page.locator("#report")).to_have_text("").await?;
        s.close().await?;
    }
    Ok(())
}

/// Deleted on the server after the page showed it (decision AW.2): the page
/// still offers "Two", the server's list no longer has it, so the server
/// refuses it, and the user is told what probably happened.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "e2e: needs `just e2e` (a served app + a Playwright browser)"]
async fn a_question_deleted_after_the_page_showed_it_is_refused_with_why() -> Result<()> {
    for path in PAGES {
        let s = open_loaded(path).await?;
        combobox(&s, "Question").select_option("q2", None).await?;
        button(&s, "Delete Two on the server").click(None).await?;
        expect(s.page.locator("#deleted"))
            .to_have_text("deleted")
            .await?;
        submit(&s).click(None).await?;
        expect(s.page.locator("#report"))
            .to_have_text("rejected")
            .await?;
        expect(s.page.locator(".fx-field-error"))
            .to_contain_text("It may have been deleted after your page showed it")
            .await?;
        s.close().await?;
    }
    Ok(())
}
