use crate::common::{
    authentication_token_from_body, create_fake_user, get_authentication_token, get_client,
    get_login_response, test_context_with_registrations, TestContext,
};
use lahak::admin::admin::errors::AdminError;
use lahak::admin::admin::list::{
    apply_date_filter, AdminListConfig, AdminListFilter, DateBucket, DateHierarchyOptions,
    DateSelection, ListPage, ListQuery,
};
use lahak::admin::admin::module::{AdminCrudModule, AdminForm, AdminSubmitResult, NoAdminForm};
use lahak::axum::extract::Request;
use lahak::axum::http::request::Parts;
use lahak::axum::Router;
use lahak::core::admin::AdminMeta;
use lahak::core::app::AppRegistration;
use lahak::core::extractors::TemplateMeta;
use lahak::core::state::AppState;
use lahak::core::urls::{RouteManifest, Url};
use lahak::url_args;
use lahak_demo::auth::models::Permission;
use reqwest::header::{ACCEPT_LANGUAGE, LOCATION};
use reqwest::{redirect::Policy, StatusCode};
use scraper::{Html, Selector};
use std::collections::HashMap;
use test_context::{test_context, AsyncTestContext};

fn listing_headers(body: &str) -> Vec<String> {
    let document = Html::parse_document(body);
    let selector = Selector::parse("table.admin-listing thead th").unwrap();
    document
        .select(&selector)
        .map(|element| element.text().collect())
        .collect()
}

fn listing_row_count(body: &str) -> usize {
    let document = Html::parse_document(body);
    let selector = Selector::parse("table.admin-listing tbody tr").unwrap();
    document.select(&selector).count()
}

fn without_bidi_isolates(body: &str) -> String {
    body.replace(['\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}'], "")
}

fn document_title(body: &str) -> String {
    let document = Html::parse_document(body);
    let selector = Selector::parse("title").unwrap();
    document.select(&selector).next().unwrap().text().collect()
}

fn listing_usernames(body: &str) -> Vec<String> {
    let document = Html::parse_document(body);
    let selector = Selector::parse("table.admin-listing tbody tr td:first-child").unwrap();
    document
        .select(&selector)
        .map(|element| element.text().collect())
        .collect()
}

fn listing_header_aria_sort(body: &str, title: &str) -> Option<String> {
    let document = Html::parse_document(body);
    let selector = Selector::parse("table.admin-listing thead th").unwrap();
    document
        .select(&selector)
        .find(|element| element.text().collect::<String>() == title)
        .and_then(|element| element.value().attr("aria-sort").map(str::to_owned))
}

fn listing_header_attr(body: &str, title: &str, attr: &str) -> Option<String> {
    let document = Html::parse_document(body);
    let header_selector = Selector::parse("table.admin-listing thead th").unwrap();
    let link_selector = Selector::parse("a").unwrap();
    for header in document.select(&header_selector) {
        if header.text().collect::<String>() != title {
            continue;
        }
        return header
            .select(&link_selector)
            .next()
            .and_then(|link| link.value().attr(attr).map(str::to_owned));
    }
    None
}

fn listing_header_link(body: &str, title: &str) -> Option<String> {
    listing_header_attr(body, title, "href")
}

fn next_page_href(body: &str) -> Option<String> {
    let document = Html::parse_document(body);
    let selector = Selector::parse("nav.admin-pagination a[rel=next]").unwrap();
    document
        .select(&selector)
        .next()
        .and_then(|link| link.value().attr("href").map(str::to_owned))
}

fn checked_filter_value(body: &str, filter_key: &str) -> Option<String> {
    let document = Html::parse_document(body);
    let selector = Selector::parse(&format!(
        r#"input[type="radio"][name="filter.{filter_key}"]"#
    ))
    .unwrap();
    document
        .select(&selector)
        .find(|input| input.value().attr("checked").is_some())
        .and_then(|input| input.value().attr("value").map(str::to_owned))
}

fn selected_filter_option(body: &str, filter_key: &str) -> Option<String> {
    let document = Html::parse_document(body);
    let selector =
        Selector::parse(&format!(r#"select[name="filter.{filter_key}"] option"#)).unwrap();
    document
        .select(&selector)
        .find(|option| option.value().attr("selected").is_some())
        .and_then(|option| option.value().attr("value").map(str::to_owned))
}

fn hidden_input_value(body: &str, name: &str) -> Option<String> {
    let document = Html::parse_document(body);
    let selector = Selector::parse(&format!(r#"input[type="hidden"][name="{name}"]"#)).unwrap();
    document
        .select(&selector)
        .next()
        .and_then(|input| input.value().attr("value").map(str::to_owned))
}

/// Return the rendered search summary text and its "total" link target.
fn search_result_summary(body: &str) -> Option<(String, String)> {
    let document = Html::parse_document(body);
    let summary_selector = Selector::parse("span.admin-search-count").unwrap();
    let link_selector = Selector::parse("a").unwrap();
    let summary = document.select(&summary_selector).next()?;
    let href = summary
        .select(&link_selector)
        .next()?
        .value()
        .attr("href")
        .map(str::to_owned)?;
    Some((summary.text().collect(), href))
}

fn date_hierarchy_links(body: &str) -> Vec<String> {
    let document = Html::parse_document(body);
    let selector = Selector::parse("nav.admin-date-hierarchy a").unwrap();
    document
        .select(&selector)
        .filter_map(|link| link.value().attr("href").map(str::to_owned))
        .collect()
}

fn vary_contains(resp: &reqwest::Response, header: &str) -> bool {
    resp.headers().get_all("vary").iter().any(|value| {
        value
            .to_str()
            .unwrap_or_default()
            .split(',')
            .any(|part| part.trim().eq_ignore_ascii_case(header))
    })
}

fn add_link_href(body: &str) -> Option<String> {
    let document = Html::parse_document(body);
    let selector = Selector::parse(r#"a[role="button"]"#).unwrap();
    document
        .select(&selector)
        .find(|link| link.text().collect::<String>().starts_with("Add "))
        .and_then(|link| link.value().attr("href").map(str::to_owned))
}

fn first_row_link_href(body: &str) -> Option<String> {
    let document = Html::parse_document(body);
    let selector = Selector::parse("table.admin-listing tbody td:first-child a").unwrap();
    document
        .select(&selector)
        .next()
        .and_then(|link| link.value().attr("href").map(str::to_owned))
}

fn next_value_from_href(href: &str) -> Option<String> {
    let base = reqwest::Url::parse("http://example.com/").unwrap();
    let url = base.join(href).ok()?;
    url.query_pairs()
        .find_map(|(key, value)| (key == "next").then(|| value.into_owned()))
}

fn next_query(next: &str) -> String {
    let mut url = reqwest::Url::parse("http://example.com/").unwrap();
    url.query_pairs_mut().append_pair("next", next);
    url.query().unwrap_or_default().to_owned()
}

fn position(names: &[String], name: &str) -> usize {
    names
        .iter()
        .position(|candidate| candidate == name)
        .unwrap_or_else(|| panic!("{name} not found in {names:?}"))
}

async fn get_admin_page(
    client: &reqwest::Client,
    ctx: &TestContext,
    admin_sub_url: Option<&str>,
) -> reqwest::Response {
    let url = match admin_sub_url {
        Some(sub_url) => format!("{}/{}/", ctx.settings.application.admin_url, sub_url),
        None => ctx.settings.application.admin_url.clone(),
    };
    client
        .get(ctx.url(&url))
        .send()
        .await
        .expect("Failed to execute request")
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_index_page_anonymous(ctx: &mut TestContext) {
    // anonumous user should not be able to access the admin page
    let client = get_client(true, Some(Policy::none()));
    let resp = get_admin_page(&client, ctx, None).await;
    assert!(resp.status().is_redirection());
    assert_eq!(
        resp.headers()
            .get("x-robots-tag")
            .and_then(|value| value.to_str().ok()),
        Some("noindex, nofollow")
    );

    let location = resp.headers()[LOCATION].to_str().unwrap();
    assert!(
        location.starts_with("/auth/login?next="),
        "unexpected redirect: {location}"
    );
    assert!(location.contains("%2Fadmin"), "{location}");
}

#[test_context(TestContext)]
#[tokio::test]
async fn admin_login_returns_to_the_admin_page(ctx: &mut TestContext) {
    let operator = create_fake_user(ctx, true, false, None).await;
    let client = get_client(true, Some(Policy::none()));

    let resp = get_admin_page(&client, ctx, None).await;
    assert!(resp.status().is_redirection());
    let login_url = resp.headers()[LOCATION].to_str().unwrap().to_owned();
    assert_eq!(login_url, "/auth/login?next=%2Fadmin");

    let token = get_authentication_token(&client, ctx, &login_url).await;
    let mut form = HashMap::new();
    form.insert("authentication_token", token);
    form.insert("next", "/admin".to_owned());
    form.insert("username", operator.username);
    form.insert("password", operator.password);

    let resp = client
        .post(ctx.url("/auth/login"))
        .form(&form)
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(resp.headers()[LOCATION], "/admin");
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_index_page_superuser(ctx: &mut TestContext) {
    // A superuser should be able to access the admin page, with models visible
    // even if is_admin is false
    let client = get_client(true, Some(Policy::none()));
    let user = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &user).await;
    assert!(resp.status().is_redirection()); // means successfull login

    let resp = get_admin_page(&client, ctx, None).await;
    assert!(&resp.status().is_success());
    assert_eq!(
        resp.headers()
            .get("x-robots-tag")
            .and_then(|value| value.to_str().ok()),
        Some("noindex, nofollow")
    );
    let body = resp.text().await.unwrap();
    assert!(&body.contains("/user"));
    assert!(&body.contains("/group"));
    assert!(
        body.contains("Admin"),
        "unexpected admin translation: {body}"
    );
    assert!(body.contains("Hello"));
    assert!(body.contains("Logout"));
    assert!(
        body.contains("/static/admin/css/admin.min.css"),
        "the admin index should load the admin stylesheet: {body}"
    );
    assert!(body.contains("/static/admin/css/pico.min.css"));
    assert!(body.contains("/static/admin/css/base.min.css"));
    assert!(body.contains("/static/admin/js/theme.js"));
    assert!(body.contains("/static/admin/js/htmx.min.js"));
    assert!(body.contains("/static/admin/js/filtered-select.js"));
    assert!(body.contains("/static/admin/css/filtered-select.min.css"));
    assert!(body.contains("hx-boost=\"true\""));
    assert!(body.contains("data-theme-toggle"));
    assert!(!body.contains("href=\"/css/pico.min.css\""));
    assert!(!body.contains("href=\"/css/main.min.css\""));
    assert!(!body.contains("src=\"/js/htmx.min.js\""));
    assert!(body.contains("class=\"admin-dashboard\""));
    assert!(body.contains("Recent actions"));

    let resp = client
        .get(ctx.url(&ctx.settings.application.admin_url))
        .header(ACCEPT_LANGUAGE, "he")
        .send()
        .await
        .unwrap();
    let body = resp.text().await.unwrap();
    assert!(body.contains("ניהול"));
    assert!(body.contains("שלום"));
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_titles_isolate_mixed_directions(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let user = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &user).await;
    assert!(resp.status().is_redirection());

    let site_name = &ctx.settings.application.site_name;
    let body = client
        .get(ctx.url(&ctx.settings.application.admin_url))
        .header(ACCEPT_LANGUAGE, "he")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(
        document_title(&body),
        format!("\u{2068}ניהול\u{2069} :: \u{2068}{site_name}\u{2069}")
    );

    let user_list_url = format!("{}/user/", ctx.settings.application.admin_url);
    let body = client
        .get(ctx.url(&user_list_url))
        .header(ACCEPT_LANGUAGE, "he")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(
        document_title(&body),
        format!(
            "\u{2068}\u{2068}משתמשים\u{2069} :: \u{2068}ניהול\u{2069}\u{2069} :: \u{2068}{site_name}\u{2069}"
        )
    );
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_index_page_non_admin_user(ctx: &mut TestContext) {
    // Non admin user should not be able to access the admin page
    // even if having model permissions
    let client = get_client(true, Some(Policy::none()));
    let permissions = [Permission::from("user_view")];
    let user = create_fake_user(ctx, false, false, Some(&permissions)).await;
    let resp = get_login_response(&client, ctx, &user).await;
    assert!(resp.status().is_redirection()); // means successfull login

    let resp = get_admin_page(&client, ctx, None).await;
    assert!(resp.status().is_redirection());
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_listing_column_titles_are_translated(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let user = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &user).await;
    assert!(resp.status().is_redirection());

    let user_list_url = format!("{}/user/", ctx.settings.application.admin_url);
    let body = client
        .get(ctx.url(&user_list_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(
        listing_headers(&body),
        [
            "Username",
            "Email",
            "First name",
            "Last name",
            "Staff",
            "Superuser",
            "Active",
        ]
    );

    let body = client
        .get(ctx.url(&user_list_url))
        .header(ACCEPT_LANGUAGE, "he")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(
        listing_headers(&body),
        [
            "שם משתמש",
            "דואר אלקטרוני",
            "שם פרטי",
            "שם משפחה",
            "צוות",
            "משתמש על",
            "פעיל",
        ]
    );

    let group_list_url = format!("{}/group/", ctx.settings.application.admin_url);
    let body = client
        .get(ctx.url(&group_list_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(listing_headers(&body), ["Name"]);

    let body = client
        .get(ctx.url(&group_list_url))
        .header(ACCEPT_LANGUAGE, "he")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(listing_headers(&body), ["שם"]);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_listing_is_paginated_and_cannot_show_all_rows(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    sqlx::query(
        "INSERT INTO lahak_users (email, username, password_hash, is_active)
         SELECT 'bulk-' || i || '@example.com',
                'bulk-' || lpad(i::text, 3, '0'),
                'x',
                TRUE
         FROM generate_series(1, 100) AS i",
    )
    .execute(&ctx.db_pool)
    .await
    .unwrap();

    let user_list_url = format!("{}/user/", ctx.settings.application.admin_url);
    let body = client
        .get(ctx.url(&user_list_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(listing_row_count(&body), 100);
    let text = without_bidi_isolates(&body);
    assert!(text.contains("Showing 1–100 of 101"), "{body}");
    assert!(body.contains("?page=2"), "{body}");
    assert!(!body.to_lowercase().contains("show all"), "{body}");

    // The range is bidi-isolated so RTL locales keep "1–100" in order.
    let hebrew = client
        .get(ctx.url(&user_list_url))
        .header(ACCEPT_LANGUAGE, "he")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(hebrew.contains("\u{2066}1–100\u{2069}"), "{hebrew}");

    let body = client
        .get(ctx.url(&format!("{user_list_url}?page=2")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(listing_row_count(&body), 1);
    assert!(
        without_bidi_isolates(&body).contains("Showing 101–101 of 101"),
        "{body}"
    );

    // Page size is server-controlled and there is no show-all mode.
    let body = client
        .get(ctx.url(&format!("{user_list_url}?all=1&per_page=5")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(listing_row_count(&body), 100);

    // Pagination keeps the requested ordering.
    let body = client
        .get(ctx.url(&format!("{user_list_url}?sort=username&dir=desc")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(
        next_page_href(&body).as_deref(),
        Some(format!("{user_list_url}?sort=username&dir=desc&page=2").as_str())
    );

    // Filters are preserved by sort and pagination links, and sorting is
    // preserved by the filter form.
    let body = client
        .get(ctx.url(&format!(
            "{user_list_url}?filter.is_active=true&sort=username&dir=desc"
        )))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(
        next_page_href(&body).as_deref(),
        Some(
            format!("{user_list_url}?sort=username&dir=desc&filter.is_active=true&page=2").as_str()
        )
    );
    assert_eq!(
        listing_header_link(&body, "Username").as_deref(),
        Some(format!("{user_list_url}?sort=username&filter.is_active=true").as_str())
    );
    assert_eq!(
        hidden_input_value(&body, "sort").as_deref(),
        Some("username")
    );
    assert_eq!(hidden_input_value(&body, "dir").as_deref(), Some("desc"));
    assert_eq!(hidden_input_value(&body, "page"), None);

    let resp = client
        .get(ctx.url(&format!("{user_list_url}?page=999")))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(resp.headers()[LOCATION], format!("{user_list_url}?page=2"));

    let resp = client
        .get(ctx.url(&format!(
            "{user_list_url}?filter.is_active=true&sort=username&dir=desc&page=999"
        )))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        resp.headers()[LOCATION],
        format!("{user_list_url}?sort=username&dir=desc&filter.is_active=true&page=2")
    );
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_listing_sorting(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    sqlx::query(
        "INSERT INTO lahak_users (email, username, password_hash, is_active)
         VALUES ('aaa-sort@example.com', 'aaa-sort', 'x', TRUE),
                ('zzz-sort@example.com', 'zzz-sort', 'x', TRUE)",
    )
    .execute(&ctx.db_pool)
    .await
    .unwrap();

    let user_list_url = format!("{}/user/", ctx.settings.application.admin_url);

    // The configured default ordering is username ascending.
    let body = client
        .get(ctx.url(&user_list_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("/static/admin/js/htmx.min.js"));
    assert!(body.contains("hx-boost=\"true\""));
    assert!(body.contains(&format!("action=\"{user_list_url}\"")));
    assert!(body.contains("id=\"admin-search-input\""));
    assert!(body.contains("hx-target=\"#admin-list-page\""));
    let expected_sort = format!("{user_list_url}?sort=username&dir=desc");
    assert_eq!(
        listing_header_attr(&body, "Username", "hx-get").as_deref(),
        Some(expected_sort.as_str())
    );
    let names = listing_usernames(&body);
    assert!(position(&names, "aaa-sort") < position(&names, "zzz-sort"));
    assert_eq!(
        listing_header_aria_sort(&body, "Username").as_deref(),
        Some("ascending")
    );
    assert_eq!(
        listing_header_link(&body, "Username").as_deref(),
        Some(expected_sort.as_str())
    );
    assert_eq!(
        listing_header_link(&body, "Email").as_deref(),
        Some(format!("{user_list_url}?sort=email").as_str())
    );
    assert_eq!(listing_header_aria_sort(&body, "Staff").as_deref(), None);
    assert_eq!(listing_header_link(&body, "Staff"), None);
    assert_eq!(
        listing_header_aria_sort(&body, "Superuser").as_deref(),
        None
    );
    assert_eq!(listing_header_link(&body, "Superuser"), None);
    assert_eq!(listing_header_aria_sort(&body, "Active").as_deref(), None);
    assert_eq!(listing_header_link(&body, "Active"), None);

    // Clicking the active header toggles the direction.
    let body = client
        .get(ctx.url(&format!("{user_list_url}?sort=username&dir=desc")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(position(&names, "zzz-sort") < position(&names, "aaa-sort"));
    assert_eq!(
        listing_header_aria_sort(&body, "Username").as_deref(),
        Some("descending")
    );
    assert_eq!(
        listing_header_link(&body, "Username").as_deref(),
        Some(format!("{user_list_url}?sort=username").as_str())
    );

    // Non-sortable columns fall back to the configured default ordering.
    let body = client
        .get(ctx.url(&format!("{user_list_url}?sort=is_admin&dir=desc")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(position(&names, "aaa-sort") < position(&names, "zzz-sort"));
    assert_eq!(
        listing_header_aria_sort(&body, "Username").as_deref(),
        Some("ascending")
    );
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_list_partial_and_no_js_fallback(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let user_list_url = format!("{}/user/", ctx.settings.application.admin_url);

    let resp = client.get(ctx.url(&user_list_url)).send().await.unwrap();
    assert!(resp.status().is_success());
    assert!(vary_contains(&resp, "HX-Request"));
    assert!(vary_contains(&resp, "HX-Boosted"));
    assert!(vary_contains(&resp, "HX-Target"));
    let full_body = resp.text().await.unwrap();
    assert!(full_body.contains("<!doctype html>"), "{full_body}");
    assert!(full_body.contains("id=\"admin-list-page\""), "{full_body}");
    assert!(full_body.contains("admin-listing"), "{full_body}");

    let resp = client
        .get(ctx.url(&user_list_url))
        .header("HX-Request", "true")
        .header("HX-Target", "admin-list-page")
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    assert!(vary_contains(&resp, "HX-Request"));
    let partial = resp.text().await.unwrap();
    assert!(
        partial
            .trim_start()
            .starts_with("<div id=\"admin-list-page\""),
        "{partial}"
    );
    assert!(!partial.contains("<!doctype html>"), "{partial}");
    assert!(!partial.contains("<body"), "{partial}");
    assert!(!partial.contains("<main"), "{partial}");
    assert!(partial.contains("admin-listing"), "{partial}");
    assert!(partial.contains("id=\"admin-search-input\""), "{partial}");

    // Boosted navigation and unmatched targets keep the full document.
    for headers in [
        vec![("HX-Request", "true")],
        vec![
            ("HX-Request", "true"),
            ("HX-Boosted", "true"),
            ("HX-Target", "admin-list-page"),
        ],
        vec![("HX-Request", "true"), ("HX-Target", "some-other-target")],
    ] {
        let mut request = client.get(ctx.url(&user_list_url));
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let resp = request.send().await.unwrap();
        assert!(resp.status().is_success());
        let body = resp.text().await.unwrap();
        assert!(body.contains("<!doctype html>"), "{body}");
        assert!(body.contains("id=\"admin-list-page\""), "{body}");
    }
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_model_form_htmx_partial_and_redirect(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let new_url = format!("{}/group/new", ctx.settings.application.admin_url);
    let resp = client.get(ctx.url(&new_url)).send().await.unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(body.contains("id=\"admin-model-form\""), "{body}");
    assert!(body.contains(&format!("action=\"{new_url}\"")), "{body}");
    let token = authentication_token_from_body(&body);

    let resp = client
        .post(ctx.url(&new_url))
        .form(&[("authentication_token", token.as_str()), ("name", "")])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(body.contains("<!doctype html>"), "{body}");
    assert!(body.contains("id=\"admin-model-form\""), "{body}");

    let resp = client
        .post(ctx.url(&new_url))
        .header("HX-Request", "true")
        .header("HX-Target", "admin-model-form")
        .form(&[("authentication_token", token.as_str()), ("name", "")])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    assert!(vary_contains(&resp, "HX-Request"));
    let body = resp.text().await.unwrap();
    assert!(
        body.trim_start()
            .starts_with("<form id=\"admin-model-form\""),
        "{body}"
    );
    assert!(!body.contains("<!doctype html>"), "{body}");
    assert!(body.contains("name=\"name\""), "{body}");

    let resp = client
        .post(ctx.url(&new_url))
        .header("HX-Request", "true")
        .header("HX-Target", "admin-model-form")
        .form(&[
            ("authentication_token", token.as_str()),
            ("name", "Htmx Group"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    let redirect = format!("{}/group/", ctx.settings.application.admin_url);
    assert_eq!(
        resp.headers().get("HX-Redirect").unwrap(),
        redirect.as_str()
    );
    let group_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM lahak_groups WHERE name = $1")
        .bind("Htmx Group")
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();

    let delete_url = format!(
        "{}/group/{group_id}/delete",
        ctx.settings.application.admin_url
    );
    let confirmation = client
        .get(ctx.url(&delete_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let token = authentication_token_from_body(&confirmation);
    let resp = client
        .post(ctx.url(&delete_url))
        .header("HX-Request", "true")
        .header("HX-Boosted", "true")
        .form(&[("authentication_token", token.as_str())])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    assert_eq!(
        resp.headers().get("HX-Redirect").unwrap(),
        redirect.as_str()
    );
    let exists: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT id FROM lahak_groups WHERE id = $1")
            .bind(group_id)
            .fetch_optional(&ctx.db_pool)
            .await
            .unwrap();
    assert!(exists.is_none());
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_model_form_save_actions(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let admin_url = ctx.settings.application.admin_url.clone();
    let new_url = format!("{admin_url}/group/new");

    let body = client
        .get(ctx.url(&new_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("name=\"_save\""), "{body}");
    assert!(body.contains("Save and continue editing"), "{body}");
    assert!(body.contains("Save and add another"), "{body}");

    // An invalid submission with a non-default action still re-renders the form.
    let token = authentication_token_from_body(&body);
    let resp = client
        .post(ctx.url(&new_url))
        .form(&[
            ("authentication_token", token.as_str()),
            ("name", ""),
            ("_continue", "1"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(body.contains("id=\"admin-model-form\""), "{body}");
    assert!(body.contains("name=\"_continue\""), "{body}");

    // On the add form, continue editing goes to the new object's edit page.
    let token = authentication_token_from_body(&body);
    let resp = client
        .post(ctx.url(&new_url))
        .form(&[
            ("authentication_token", token.as_str()),
            ("name", "Continue Group"),
            ("_continue", "1"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());
    let group_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM lahak_groups WHERE name = $1")
        .bind("Continue Group")
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();
    let edit_url = format!("{admin_url}/group/{group_id}");
    assert_eq!(resp.headers()[LOCATION], edit_url.as_str());

    // The edit page also renders all three buttons, and htmx redirects back to
    // the same edit page after saving and continuing.
    let edit_body = client
        .get(ctx.url(&edit_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(edit_body.contains("name=\"_save\""), "{edit_body}");
    assert!(edit_body.contains("name=\"_continue\""), "{edit_body}");
    assert!(edit_body.contains("name=\"_addanother\""), "{edit_body}");
    let token = authentication_token_from_body(&edit_body);
    let resp = client
        .post(ctx.url(&edit_url))
        .header("HX-Request", "true")
        .header("HX-Target", "admin-model-form")
        .form(&[
            ("authentication_token", token.as_str()),
            ("name", "Continue Group Renamed"),
            ("_continue", "1"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    assert_eq!(
        resp.headers().get("HX-Redirect").unwrap(),
        edit_url.as_str()
    );
    let name: String = sqlx::query_scalar("SELECT name FROM lahak_groups WHERE id = $1")
        .bind(group_id)
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();
    assert_eq!(name, "Continue Group Renamed");

    // On the edit form, save and add another goes to the add endpoint, not the
    // edit endpoint, and preserves the next target.
    let next = "/admin/group/?q=Renamed";
    let next_query_value = next_query(next);
    let edit_with_next = format!("{edit_url}?{next_query_value}");
    let token = get_authentication_token(&client, ctx, &edit_with_next).await;
    let resp = client
        .post(ctx.url(&edit_with_next))
        .form(&[
            ("authentication_token", token.as_str()),
            ("name", "Continue Group Renamed"),
            ("_addanother", "1"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());
    let expected_add = format!("{admin_url}/group/new?{next_query_value}");
    assert_eq!(resp.headers()[LOCATION], expected_add.as_str());

    // Save and continue editing from an edit form preserves next.
    let token = get_authentication_token(&client, ctx, &edit_with_next).await;
    let resp = client
        .post(ctx.url(&edit_with_next))
        .form(&[
            ("authentication_token", token.as_str()),
            ("name", "Continue Group Renamed"),
            ("_continue", "1"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());
    assert_eq!(resp.headers()[LOCATION], edit_with_next.as_str());

    // Save and add another on the add form returns to the add form.
    let new_with_next = format!("{new_url}?{next_query_value}");
    let token = get_authentication_token(&client, ctx, &new_with_next).await;
    let resp = client
        .post(ctx.url(&new_with_next))
        .form(&[
            ("authentication_token", token.as_str()),
            ("name", "Another Group"),
            ("_addanother", "1"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());
    assert_eq!(resp.headers()[LOCATION], new_with_next.as_str());
    let created: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM lahak_groups WHERE name = $1")
        .bind("Another Group")
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();
    assert_eq!(created, 1);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_model_form_save_buttons_respect_permissions(ctx: &mut TestContext) {
    let admin_url = ctx.settings.application.admin_url.clone();

    // An add-only administrator sees save and add another, but not continue.
    let adder = create_fake_user(ctx, true, false, Some(&[Permission::from("group_add")])).await;
    let adder_client = get_client(true, Some(Policy::none()));
    let resp = get_login_response(&adder_client, ctx, &adder).await;
    assert!(resp.status().is_redirection());
    let new_url = format!("{admin_url}/group/new");
    let body = adder_client
        .get(ctx.url(&new_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("name=\"_save\""), "{body}");
    assert!(body.contains("name=\"_addanother\""), "{body}");
    assert!(!body.contains("name=\"_continue\""), "{body}");

    // A change-only administrator sees save and continue, but not add another.
    let group_id: uuid::Uuid =
        sqlx::query_scalar("INSERT INTO lahak_groups (name) VALUES ($1) RETURNING id")
            .bind("Permission Group")
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    let changer =
        create_fake_user(ctx, true, false, Some(&[Permission::from("group_change")])).await;
    let changer_client = get_client(true, Some(Policy::none()));
    let resp = get_login_response(&changer_client, ctx, &changer).await;
    assert!(resp.status().is_redirection());
    let edit_url = format!("{admin_url}/group/{group_id}");
    let body = changer_client
        .get(ctx.url(&edit_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("name=\"_save\""), "{body}");
    assert!(body.contains("name=\"_continue\""), "{body}");
    assert!(!body.contains("name=\"_addanother\""), "{body}");
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_listing_static_filters(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    sqlx::query(
        "INSERT INTO lahak_users (email, username, password_hash, is_admin, is_superuser, is_active)
         VALUES ('active-admin@example.com', 'active-admin', 'x', TRUE, FALSE, TRUE),
                ('inactive@example.com', 'inactive-user', 'x', FALSE, FALSE, FALSE),
                ('other-superuser@example.com', 'other-superuser', 'x', FALSE, TRUE, TRUE)",
    )
    .execute(&ctx.db_pool)
    .await
    .unwrap();

    let user_list_url = format!("{}/user/", ctx.settings.application.admin_url);

    let body = client
        .get(ctx.url(&format!("{user_list_url}?filter.is_active=false")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(names.iter().any(|name| name == "inactive-user"));
    assert!(!names.iter().any(|name| name == "active-admin"));
    assert!(!names.iter().any(|name| name == "other-superuser"));
    assert_eq!(
        checked_filter_value(&body, "is_active").as_deref(),
        Some("false")
    );

    let body = client
        .get(ctx.url(&format!("{user_list_url}?filter.is_admin=true")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(names.iter().any(|name| name == "active-admin"));
    assert!(!names.iter().any(|name| name == "inactive-user"));
    assert!(!names.iter().any(|name| name == "other-superuser"));

    let body = client
        .get(ctx.url(&format!("{user_list_url}?filter.is_superuser=true")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(names.iter().any(|name| name == "other-superuser"));
    assert!(!names.iter().any(|name| name == "active-admin"));
    assert!(!names.iter().any(|name| name == "inactive-user"));

    // Unknown filter keys and invalid values are ignored.
    let body = client
        .get(ctx.url(&format!(
            "{user_list_url}?filter.unknown=true&filter.is_active=maybe"
        )))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(names.iter().any(|name| name == "active-admin"));
    assert!(names.iter().any(|name| name == "inactive-user"));
    assert_eq!(
        checked_filter_value(&body, "is_active").as_deref(),
        Some("")
    );

    let body = client
        .get(ctx.url(&user_list_url))
        .header(ACCEPT_LANGUAGE, "he")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("סינון"), "{body}");
    assert!(body.contains("הכל"), "{body}");
    assert!(body.contains("כן"), "{body}");
    assert!(body.contains("לא"), "{body}");
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_listing_dynamic_group_filter(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    sqlx::query(
        "INSERT INTO lahak_users (email, username, password_hash, is_active)
         VALUES ('group-member@example.com', 'group-member', 'x', TRUE),
                ('group-outsider@example.com', 'group-outsider', 'x', TRUE)",
    )
    .execute(&ctx.db_pool)
    .await
    .unwrap();

    let group_id: uuid::Uuid =
        sqlx::query_scalar("INSERT INTO lahak_groups (name) VALUES ('Filter Group') RETURNING id")
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    let member_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = 'group-member'")
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    sqlx::query("INSERT INTO lahak_users_groups (user_id, group_id) VALUES ($1, $2)")
        .bind(member_id)
        .bind(group_id)
        .execute(&ctx.db_pool)
        .await
        .unwrap();

    let user_list_url = format!("{}/user/", ctx.settings.application.admin_url);
    let body = client
        .get(ctx.url(&format!("{user_list_url}?filter.group={group_id}")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(names.iter().any(|name| name == "group-member"));
    assert!(!names.iter().any(|name| name == "group-outsider"));
    assert!(!names.iter().any(|name| name == &operator.username));
    assert!(body.contains("Filter Group"));
    let group_id_text = group_id.to_string();
    assert_eq!(
        selected_filter_option(&body, "group").as_deref(),
        Some(group_id_text.as_str())
    );
}

struct DateTestAdmin;

const DATE_TEST_META: AdminMeta = AdminMeta::builder("dateitem")
    .verbose_name("Date Item")
    .verbose_name_plural("Date Items")
    .group_title("Tests")
    .list_columns(&["username"])
    .build();

const DATE_TEST_LIST: AdminListConfig = AdminListConfig::new()
    .sortable(&["username"])
    .default_ordering(&["username"])
    .filters(&[AdminListFilter::boolean("is_active")])
    .date_hierarchy("created_at");

#[lahak::async_trait]
impl AdminCrudModule for DateTestAdmin {
    const META: &'static AdminMeta = &DATE_TEST_META;
    const LIST: AdminListConfig = DATE_TEST_LIST;
    type AddForm = NoAdminForm;
    type EditForm = NoAdminForm;

    async fn get_list(
        state: &AppState,
        query: &ListQuery,
        _request: &Request,
    ) -> Result<ListPage, AdminError> {
        let mut count_builder = sqlx::QueryBuilder::<sqlx::Postgres>::new(
            "SELECT COUNT(*) FROM lahak_users WHERE TRUE",
        );
        apply_date_filter(&mut count_builder, "created_at", query.date.as_ref())?;
        let total: i64 = count_builder
            .build_query_scalar()
            .fetch_one(&state.db_pool)
            .await
            .map_err(AdminError::internal)?;
        let total = usize::try_from(total).unwrap_or(usize::MAX);
        let offset = query.offset().min(total);
        if offset >= total {
            return Ok(ListPage::new(Vec::new(), total));
        }

        let mut builder = sqlx::QueryBuilder::<sqlx::Postgres>::new(
            "SELECT id, username FROM lahak_users WHERE TRUE",
        );
        apply_date_filter(&mut builder, "created_at", query.date.as_ref())?;
        let descending = query
            .ordering
            .first()
            .is_some_and(|order| order.column == "username" && order.descending);
        builder
            .push(" ORDER BY username ")
            .push(if descending { "DESC" } else { "ASC" })
            .push(" LIMIT ")
            .push_bind(query.per_page as i64)
            .push(" OFFSET ")
            .push_bind(i64::try_from(offset).unwrap_or(i64::MAX));
        let rows: Vec<(uuid::Uuid, String)> = builder
            .build_query_as()
            .fetch_all(&state.db_pool)
            .await
            .map_err(AdminError::internal)?;
        let rows = rows
            .into_iter()
            .map(|(id, username)| {
                lahak::serde_json::json!({
                    "id": id.to_string(),
                    "username": username,
                    "is_active": true,
                })
            })
            .collect();
        Ok(ListPage::new(rows, total))
    }

    async fn get_date_hierarchy(
        state: &AppState,
        _field: &'static str,
        selection: Option<&DateSelection>,
        _request: &Parts,
    ) -> Result<DateHierarchyOptions, AdminError> {
        let years: Vec<i32> = sqlx::query_scalar(
            "SELECT DISTINCT EXTRACT(YEAR FROM created_at)::int AS year
             FROM lahak_users
             ORDER BY year DESC",
        )
        .fetch_all(&state.db_pool)
        .await
        .map_err(AdminError::internal)?;
        let mut options = DateHierarchyOptions {
            years: years
                .into_iter()
                .map(|year| DateBucket::new(DateSelection::year(year), year.to_string()))
                .collect(),
            ..DateHierarchyOptions::default()
        };
        let Some(selection) = selection else {
            return Ok(options);
        };

        let year = selection.year;
        let months: Vec<i32> = sqlx::query_scalar(
            "SELECT DISTINCT EXTRACT(MONTH FROM created_at)::int
             FROM lahak_users
             WHERE EXTRACT(YEAR FROM created_at) = $1
             ORDER BY 1",
        )
        .bind(year)
        .fetch_all(&state.db_pool)
        .await
        .map_err(AdminError::internal)?;
        options.months = months
            .into_iter()
            .map(|month| {
                DateBucket::new(
                    DateSelection::month(year, month as u8),
                    format!("{year}-{month:02}"),
                )
            })
            .collect();
        if let Some(month) = selection.month {
            let days: Vec<i32> = sqlx::query_scalar(
                "SELECT DISTINCT EXTRACT(DAY FROM created_at)::int
                 FROM lahak_users
                 WHERE EXTRACT(YEAR FROM created_at) = $1
                   AND EXTRACT(MONTH FROM created_at) = $2
                 ORDER BY 1",
            )
            .bind(year)
            .bind(month as i32)
            .fetch_all(&state.db_pool)
            .await
            .map_err(AdminError::internal)?;
            options.days = days
                .into_iter()
                .map(|day| {
                    DateBucket::new(
                        DateSelection::day(year, month, day as u8),
                        format!("{year}-{month:02}-{day:02}"),
                    )
                })
                .collect();
        }
        Ok(options)
    }

    async fn get_add_form(_state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        Ok(None)
    }

    async fn get_edit_form(
        _state: &AppState,
        _meta: &TemplateMeta,
        _id: &str,
    ) -> Result<Option<Self::EditForm>, AdminError> {
        Ok(None)
    }
}

#[tokio::test]
async fn test_admin_listing_date_hierarchy() {
    let mut ctx = test_context_with_registrations(|registrations| {
        registrations.push(
            AppRegistration::new("date-test", "", Router::new())
                .with_admin_module(lahak::admin::crud::<DateTestAdmin>()),
        );
    })
    .await;
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(&mut ctx, false, true, None).await;
    let resp = get_login_response(&client, &mut ctx, &operator).await;
    assert!(resp.status().is_redirection());

    sqlx::query(
        "INSERT INTO lahak_users (email, username, password_hash, is_active, created_at)
         VALUES ('date-2024-jan@example.com', 'date-2024-jan', 'x', TRUE, '2024-01-15 12:00:00+00'),
                ('date-2024-feb@example.com', 'date-2024-feb', 'x', TRUE, '2024-02-20 12:00:00+00'),
                ('date-2023@example.com', 'date-2023', 'x', TRUE, '2023-05-01 12:00:00+00')",
    )
    .execute(&ctx.db_pool)
    .await
    .unwrap();

    let list_url = format!("{}/dateitem/", ctx.settings.application.admin_url);
    let body = client
        .get(ctx.url(&list_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let links = date_hierarchy_links(&body);
    assert!(links.iter().any(|link| link.contains("date=2024")));
    assert!(links.iter().any(|link| link.contains("date=2023")));
    assert!(body.contains("Date hierarchy"), "{body}");

    let body = client
        .get(ctx.url(&format!("{list_url}?date=2024")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(names.iter().any(|name| name == "date-2024-jan"));
    assert!(names.iter().any(|name| name == "date-2024-feb"));
    assert!(!names.iter().any(|name| name == "date-2023"));
    let links = date_hierarchy_links(&body);
    assert!(links.iter().any(|link| link.contains("date=2024-01")));
    assert!(links.iter().any(|link| link.contains("date=2024-02")));
    assert!(body.contains("All dates"), "{body}");

    let body = client
        .get(ctx.url(&format!("{list_url}?date=2024-02")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(names.iter().any(|name| name == "date-2024-feb"));
    assert!(!names.iter().any(|name| name == "date-2024-jan"));
    assert!(!names.iter().any(|name| name == "date-2023"));
    assert!(date_hierarchy_links(&body)
        .iter()
        .any(|link| link.contains("date=2024-02-20")));

    let body = client
        .get(ctx.url(&format!("{list_url}?date=2024-02-20")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(names.iter().any(|name| name == "date-2024-feb"));
    assert!(!names.iter().any(|name| name == "date-2023"));

    let body = client
        .get(ctx.url(&format!("{list_url}?date=2023")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(names.iter().any(|name| name == "date-2023"));

    let body = client
        .get(ctx.url(&format!("{list_url}?date=2024-13")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(names.iter().any(|name| name == "date-2023"));
    assert!(names.iter().any(|name| name == "date-2024-jan"));

    // Date selection is preserved by sorting and filters.
    let body = client
        .get(ctx.url(&format!(
            "{list_url}?date=2024&filter.is_active=true&sort=username&dir=desc"
        )))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let header = listing_header_link(&body, "Username").unwrap();
    assert!(header.contains("date=2024"), "{header}");
    assert!(header.contains("filter.is_active=true"), "{header}");
    assert_eq!(hidden_input_value(&body, "date").as_deref(), Some("2024"));
    assert!(date_hierarchy_links(&body).iter().any(|link| {
        link.contains("date=2024-01")
            && link.contains("filter.is_active=true")
            && link.contains("sort=username")
    }));

    ctx.teardown().await;
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_user_admin_listing_has_no_date_hierarchy(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    sqlx::query(
        "INSERT INTO lahak_users (email, username, password_hash, is_active, created_at)
         VALUES ('no-date-filter@example.com', 'no-date-filter', 'x', TRUE, '2023-05-01 12:00:00+00')",
    )
    .execute(&ctx.db_pool)
    .await
    .unwrap();

    let user_list_url = format!("{}/user/", ctx.settings.application.admin_url);
    let body = client
        .get(ctx.url(&format!("{user_list_url}?date=2024")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(date_hierarchy_links(&body).is_empty());
    assert!(!body.contains("admin-date-hierarchy"), "{body}");
    let names = listing_usernames(&body);
    assert!(names.iter().any(|name| name == "no-date-filter"));
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_listing_search(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    sqlx::query(
        "INSERT INTO lahak_users (email, username, password_hash, is_active)
         VALUES ('alice@example.com', 'alice-search', 'x', TRUE),
                ('bob@example.com', 'bob-search', 'x', TRUE),
                ('alice-other@example.com', 'other-alice', 'x', TRUE),
                ('carol@example.com', 'carol-inactive', 'x', FALSE)",
    )
    .execute(&ctx.db_pool)
    .await
    .unwrap();

    let user_list_url = format!("{}/user/", ctx.settings.application.admin_url);
    let body = client
        .get(ctx.url(&format!("{user_list_url}?q=alice")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(names.iter().any(|name| name == "alice-search"));
    assert!(names.iter().any(|name| name == "other-alice"));
    assert!(!names.iter().any(|name| name == "bob-search"));
    assert!(body.contains(r#"name="q""#), "{body}");
    assert!(body.contains(r#"value="alice""#), "{body}");
    let (summary, total_href) =
        search_result_summary(&body).expect("filtered search shows a result summary");
    assert_eq!(without_bidi_isolates(&summary), "2 results (5 total)");
    assert_eq!(total_href, user_list_url);

    let body = client
        .get(ctx.url(&format!("{user_list_url}?q=no-such-user")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!listing_usernames(&body)
        .iter()
        .any(|name| name.contains("alice") || name.contains("bob")));
    assert!(body.contains("No items found"), "{body}");
    let (summary, total_href) =
        search_result_summary(&body).expect("empty search result still shows a result summary");
    assert_eq!(without_bidi_isolates(&summary), "0 results (5 total)");
    assert_eq!(total_href, user_list_url);
    assert!(
        body.contains(&format!("hx-get=\"{user_list_url}\"")),
        "{body}"
    );

    let body = client
        .get(ctx.url(&format!("{user_list_url}?q=alice")))
        .header(ACCEPT_LANGUAGE, "he")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let (summary, total_href) =
        search_result_summary(&body).expect("Hebrew search shows a result summary");
    assert_eq!(without_bidi_isolates(&summary), "2 תוצאות (סה\"כ 5)");
    assert_eq!(total_href, user_list_url);

    // The summary is also shown when a filter (rather than the search box)
    // reduced the list, and the total link clears every list constraint.
    let body = client
        .get(ctx.url(&format!("{user_list_url}?filter.is_active=false")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let (summary, total_href) =
        search_result_summary(&body).expect("filtered list shows a result summary");
    assert_eq!(without_bidi_isolates(&summary), "1 result (5 total)");
    assert_eq!(total_href, user_list_url);

    // An unfiltered list already shows the full count in the footer.
    let body = client
        .get(ctx.url(&user_list_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(search_result_summary(&body).is_none());

    // Search is case-insensitive and wildcard characters are treated literally.
    let body = client
        .get(ctx.url(&format!("{user_list_url}?q=ALICE")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(listing_usernames(&body)
        .iter()
        .any(|name| name == "alice-search"));

    let body = client
        .get(ctx.url(&format!("{user_list_url}?q=%25")))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let names = listing_usernames(&body);
    assert!(!names.iter().any(|name| name == "alice-search"));
    assert!(!names.iter().any(|name| name == "bob-search"));

    // Search state survives sorting and filters, and vice versa.
    let body = client
        .get(ctx.url(&format!(
            "{user_list_url}?q=alice&filter.is_active=true&sort=username&dir=desc"
        )))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let header = listing_header_link(&body, "Username").unwrap();
    assert!(header.contains("q=alice"), "{header}");
    assert!(header.contains("filter.is_active=true"), "{header}");
    assert_eq!(hidden_input_value(&body, "q").as_deref(), Some("alice"));
    assert_eq!(
        hidden_input_value(&body, "filter.is_active").as_deref(),
        Some("true")
    );
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_listing_item_links_preserve_state(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    sqlx::query(
        "INSERT INTO lahak_users (email, username, password_hash, is_active)
         VALUES ('state-alice@example.com', 'state-alice', 'x', TRUE),
                ('state-bob@example.com', 'state-bob', 'x', TRUE)",
    )
    .execute(&ctx.db_pool)
    .await
    .unwrap();

    let user_list_url = format!("{}/user/", ctx.settings.application.admin_url);
    let body = client
        .get(ctx.url(&format!(
            "{user_list_url}?filter.is_active=true&sort=username&dir=desc&q=state"
        )))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();

    let expected_next =
        format!("{user_list_url}?sort=username&dir=desc&filter.is_active=true&q=state");
    let add_href = add_link_href(&body).expect("add link");
    let row_href = first_row_link_href(&body).expect("row link");
    assert_eq!(
        next_value_from_href(&add_href).as_deref(),
        Some(expected_next.as_str())
    );
    assert_eq!(
        next_value_from_href(&row_href).as_deref(),
        Some(expected_next.as_str())
    );
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_item_redirects_back_to_list_state(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, true, false, Some(&[Permission::from("group_add")])).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let next = "/admin/group/?sort=name&q=Editors";
    let new_url = format!("/admin/group/new?{}", next_query(next));
    let authentication_token = get_authentication_token(&client, ctx, &new_url).await;
    let resp = client
        .post(ctx.url(&new_url))
        .form(&[
            ("name", "State Group"),
            ("authentication_token", &authentication_token),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());
    assert_eq!(resp.headers()[LOCATION], next);

    // External or protocol-relative targets are ignored.
    let unsafe_url = format!("/admin/group/new?{}", next_query("//evil.example/steal"));
    let authentication_token = get_authentication_token(&client, ctx, &unsafe_url).await;
    let resp = client
        .post(ctx.url(&unsafe_url))
        .form(&[
            ("name", "Unsafe Group"),
            ("authentication_token", &authentication_token),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());
    assert_eq!(resp.headers()[LOCATION], "/admin/group/");
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_listing_empty_state(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let group_list_url = format!("{}/group/", ctx.settings.application.admin_url);
    let body = client
        .get(ctx.url(&group_list_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("No items found"), "{body}");
    assert_eq!(listing_row_count(&body), 1);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_user_perms(ctx: &mut TestContext) {
    // Admin user should to see just the models he has permissions for
    let client = get_client(true, Some(Policy::none()));
    let permissions = [Permission::from("user_view")];
    let user = create_fake_user(ctx, true, false, Some(&permissions)).await;
    let resp = get_login_response(&client, ctx, &user).await;
    assert!(resp.status().is_redirection()); // means successfull login

    let resp = get_admin_page(&client, ctx, None).await;
    assert!(&resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(&body.contains("/user/"));

    // should not see the group model
    assert!(!&body.contains("/group/"));

    // should be able to access the user model
    let resp = get_admin_page(&client, ctx, Some("user")).await;
    assert!(&resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(body.contains("/static/admin/css/admin.min.css"));

    // should not be able to access the group model
    let resp = get_admin_page(&client, ctx, Some("group")).await;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_change_password_htmx_partial_and_redirect(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let target = create_fake_user(ctx, false, false, None).await;
    let operator =
        create_fake_user(ctx, true, false, Some(&[Permission::from("user_change")])).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let target_id: (uuid::Uuid,) = sqlx::query_as("SELECT id FROM lahak_users WHERE username = $1")
        .bind(&target.username)
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();
    let edit_url = format!(
        "{}/user/{}",
        ctx.settings.application.admin_url, target_id.0
    );
    let password_url = format!("{edit_url}/change-password");
    let resp = client.get(ctx.url(&password_url)).send().await.unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(body.contains("id=\"admin-change-password-form\""), "{body}");
    assert!(
        body.contains(&format!("action=\"{password_url}\"")),
        "{body}"
    );
    let authentication_token = authentication_token_from_body(&body);

    let resp = client
        .post(ctx.url(&password_url))
        .form(&[
            ("authentication_token", authentication_token.as_str()),
            ("password", "new-password"),
            ("password_again", "different-password"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(body.contains("<!doctype html>"), "{body}");

    let resp = client
        .post(ctx.url(&password_url))
        .header("HX-Request", "true")
        .header("HX-Target", "admin-change-password-form")
        .form(&[
            ("authentication_token", authentication_token.as_str()),
            ("password", "new-password"),
            ("password_again", "different-password"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    assert!(vary_contains(&resp, "HX-Request"));
    let body = resp.text().await.unwrap();
    assert!(
        body.trim_start()
            .starts_with("<form id=\"admin-change-password-form\""),
        "{body}"
    );
    assert!(!body.contains("<!doctype html>"), "{body}");

    let resp = client
        .post(ctx.url(&password_url))
        .header("HX-Request", "true")
        .header("HX-Target", "admin-change-password-form")
        .form(&[
            ("authentication_token", authentication_token.as_str()),
            ("password", "new-password"),
            ("password_again", "new-password"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    assert_eq!(
        resp.headers().get("HX-Redirect").unwrap(),
        edit_url.as_str()
    );
    let password_hash: String =
        sqlx::query_scalar("SELECT password_hash FROM lahak_users WHERE id = $1")
            .bind(target_id.0)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    assert!(djangohashers::check_password_tolerant(
        "new-password",
        &password_hash
    ));
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_user_change_password_action_requires_change_permission(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let target = create_fake_user(ctx, false, false, None).await;
    let operator = create_fake_user(
        ctx,
        true,
        false,
        Some(&[
            Permission::from("user_add"),
            Permission::from("user_change"),
        ]),
    )
    .await;
    let target_id: (uuid::Uuid,) = sqlx::query_as("SELECT id FROM lahak_users WHERE username = $1")
        .bind(&target.username)
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();

    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let edit_url = format!(
        "{}/user/{}",
        ctx.settings.application.admin_url, target_id.0
    );
    let resp = client.get(ctx.url(&edit_url)).send().await.unwrap();
    assert!(resp.status().is_success());
    let edit_body = resp.text().await.unwrap();
    assert!(edit_body.contains("change-password"));
    assert!(
        !edit_body.contains("name=\"password\""),
        "the edit form should not render password fields: {edit_body}"
    );
    assert!(edit_body.contains("<details class=\"admin-fieldset\""));
    assert!(edit_body.contains("<summary>Personal info</summary>"));
    assert!(edit_body.contains("Personal info"));
    assert!(edit_body.contains("Permissions"));
    assert!(edit_body.contains("data-filtered-select"));
    assert!(
        edit_body.matches("data-filtered-select").count() >= 2,
        "groups and user permissions should use filtered multi-selects: {edit_body}"
    );
    assert!(edit_body.contains("Important dates"));
    assert!(edit_body.contains("********"));
    assert!(edit_body.contains(&format!("href=\"{edit_url}/change-password\"")));

    let new_url = format!("{}/user/new", ctx.settings.application.admin_url);
    let resp = client.get(ctx.url(&new_url)).send().await.unwrap();
    assert!(resp.status().is_success());
    let new_body = resp.text().await.unwrap();
    assert!(new_body.contains("name=\"password\""));
    assert!(new_body.contains("name=\"password_again\""));
    assert!(!new_body.contains("name=\"is_superuser\""));
    assert!(!new_body.contains("name=\"is_admin\""));
    assert!(!new_body.contains("name=\"groups\""));

    let password_url = format!("{edit_url}/change-password");
    let resp = client.get(ctx.url(&password_url)).send().await.unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    let authentication_token = authentication_token_from_body(&body);
    assert!(body.contains("/static/admin/css/admin.min.css"));
    assert!(body.contains("/static/admin/js/htmx.min.js"));
    assert!(body.contains("hx-boost=\"true\""));
    assert!(body.contains("class=\"admin-fieldset\""));
    assert_eq!(
        body.matches("name=\"authentication_token\"").count(),
        1,
        "the CSRF token should only be rendered as a hidden field: {body}"
    );
    assert!(body.contains("name=\"password\""));
    assert!(body.contains("name=\"password_again\""));
    assert!(body.contains(&target.username));
    assert!(body.contains(&target.email));
    assert!(body.contains(&format!("href=\"{password_url}\"")));

    let mut password_form = std::collections::HashMap::new();
    password_form.insert("password", "new-password");
    password_form.insert("password_again", "new-password");
    password_form.insert("authentication_token", &authentication_token);
    let resp = client
        .post(ctx.url(&password_url))
        .form(&password_form)
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());
    let password_hash: String =
        sqlx::query_scalar("SELECT password_hash FROM lahak_users WHERE id = $1")
            .bind(target_id.0)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    assert!(djangohashers::check_password_tolerant(
        "new-password",
        &password_hash
    ));

    let no_permission = get_client(true, Some(Policy::none()));
    let viewer = create_fake_user(ctx, true, false, Some(&[Permission::from("user_view")])).await;
    let resp = get_login_response(&no_permission, ctx, &viewer).await;
    assert!(resp.status().is_redirection());
    let resp = no_permission
        .get(ctx.url(&password_url))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_user_edit_assigns_multiple_groups_without_password(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let target = create_fake_user(ctx, false, false, None).await;
    let operator =
        create_fake_user(ctx, true, false, Some(&[Permission::from("user_change")])).await;
    let target_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&target.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    let editors: uuid::Uuid =
        sqlx::query_scalar("INSERT INTO lahak_groups (name) VALUES ($1) RETURNING id")
            .bind("Editors")
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    let reviewers: uuid::Uuid =
        sqlx::query_scalar("INSERT INTO lahak_groups (name) VALUES ($1) RETURNING id")
            .bind("Reviewers")
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();

    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let edit_url = format!("{}/user/{target_id}", ctx.settings.application.admin_url);
    let authentication_token = get_authentication_token(&client, ctx, &edit_url).await;
    let editors_id = editors.to_string();
    let reviewers_id = reviewers.to_string();
    let resp = client
        .post(ctx.url(&edit_url))
        .form(&[
            ("authentication_token", authentication_token.as_str()),
            ("username", target.username.as_str()),
            ("email", target.email.as_str()),
            ("is_active", "true"),
            ("groups", editors_id.as_str()),
            ("groups", reviewers_id.as_str()),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());

    let mut assigned: Vec<uuid::Uuid> =
        sqlx::query_scalar("SELECT group_id FROM lahak_users_groups WHERE user_id = $1")
            .bind(target_id)
            .fetch_all(&ctx.db_pool)
            .await
            .unwrap();
    assigned.sort();
    let mut expected = vec![editors, reviewers];
    expected.sort();
    assert_eq!(assigned, expected);

    // Editing the profile must not touch the password.
    let password_hash: String =
        sqlx::query_scalar("SELECT password_hash FROM lahak_users WHERE id = $1")
            .bind(target_id)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    assert!(djangohashers::check_password_tolerant(
        &target.password,
        &password_hash
    ));
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_continue_editing_saves_filtered_select_values(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let target = create_fake_user(ctx, false, false, None).await;
    let target_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&target.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    let editors: uuid::Uuid =
        sqlx::query_scalar("INSERT INTO lahak_groups (name) VALUES ($1) RETURNING id")
            .bind("Continue Editors")
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    let reviewers: uuid::Uuid =
        sqlx::query_scalar("INSERT INTO lahak_groups (name) VALUES ($1) RETURNING id")
            .bind("Continue Reviewers")
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();

    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let edit_url = format!("{}/user/{target_id}", ctx.settings.application.admin_url);
    let authentication_token = get_authentication_token(&client, ctx, &edit_url).await;
    let editors_id = editors.to_string();
    let reviewers_id = reviewers.to_string();
    let resp = client
        .post(ctx.url(&edit_url))
        .header("HX-Request", "true")
        .header("HX-Target", "admin-model-form")
        .form(&[
            ("authentication_token", authentication_token.as_str()),
            ("username", target.username.as_str()),
            ("email", target.email.as_str()),
            ("is_active", "true"),
            ("groups", editors_id.as_str()),
            ("groups", reviewers_id.as_str()),
            ("_continue", "1"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    assert_eq!(
        resp.headers().get("HX-Redirect").unwrap(),
        edit_url.as_str()
    );

    let mut assigned: Vec<uuid::Uuid> =
        sqlx::query_scalar("SELECT group_id FROM lahak_users_groups WHERE user_id = $1")
            .bind(target_id)
            .fetch_all(&ctx.db_pool)
            .await
            .unwrap();
    assigned.sort();
    let mut expected = vec![editors, reviewers];
    expected.sort();
    assert_eq!(assigned, expected);

    let edit_body = client
        .get(ctx.url(&edit_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        edit_body.contains(&format!("value=\"{editors_id}\" selected")),
        "{edit_body}"
    );
    assert!(
        edit_body.contains(&format!("value=\"{reviewers_id}\" selected")),
        "{edit_body}"
    );
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_user_edit_manages_direct_permissions(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let target = create_fake_user(ctx, false, false, None).await;
    let target_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&target.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();

    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let edit_url = format!("{}/user/{target_id}", ctx.settings.application.admin_url);
    let authentication_token = get_authentication_token(&client, ctx, &edit_url).await;
    let resp = client
        .post(ctx.url(&edit_url))
        .form(&[
            ("authentication_token", authentication_token.as_str()),
            ("username", target.username.as_str()),
            ("email", target.email.as_str()),
            ("is_active", "true"),
            ("user_permissions", "user_view"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());

    let granted: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1
            FROM lahak_user_permissions
            JOIN lahak_permissions ON lahak_permissions.id = lahak_user_permissions.permission_id
            WHERE lahak_user_permissions.user_id = $1 AND lahak_permissions.name = 'user_view'
        )",
    )
    .bind(target_id)
    .fetch_one(&ctx.db_pool)
    .await
    .unwrap();
    assert!(granted, "the edit form should assign direct permissions");

    // A non-superuser may not change the target's direct permissions.
    let editor = create_fake_user(ctx, true, false, Some(&[Permission::from("user_change")])).await;
    let editor_client = get_client(true, Some(Policy::none()));
    let resp = get_login_response(&editor_client, ctx, &editor).await;
    assert!(resp.status().is_redirection());
    let authentication_token = get_authentication_token(&editor_client, ctx, &edit_url).await;
    let resp = editor_client
        .post(ctx.url(&edit_url))
        .form(&[
            ("authentication_token", authentication_token.as_str()),
            ("username", target.username.as_str()),
            ("email", target.email.as_str()),
            ("is_active", "true"),
            ("user_permissions", "user_view"),
            ("user_permissions", "user_delete"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_user_delete(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let target = create_fake_user(ctx, false, false, None).await;
    let operator = create_fake_user(
        ctx,
        true,
        false,
        Some(&[
            Permission::from("user_change"),
            Permission::from("user_delete"),
        ]),
    )
    .await;
    let target_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&target.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();

    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let edit_url = format!("{}/user/{target_id}", ctx.settings.application.admin_url);
    let edit_body = client
        .get(ctx.url(&edit_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(edit_body.contains(&format!("href=\"{edit_url}/delete\"")));

    let delete_url = format!("{edit_url}/delete");
    let resp = client.get(ctx.url(&delete_url)).send().await.unwrap();
    assert!(resp.status().is_success());
    let confirmation_body = resp.text().await.unwrap();
    let authentication_token = authentication_token_from_body(&confirmation_body);
    assert!(confirmation_body.contains(&target.username));
    let still_exists: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE id = $1")
            .bind(target_id)
            .fetch_optional(&ctx.db_pool)
            .await
            .unwrap();
    assert!(still_exists.is_some());

    let resp = client
        .post(ctx.url(&delete_url))
        .form(&[("authentication_token", "invalid")])
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let still_exists: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE id = $1")
            .bind(target_id)
            .fetch_optional(&ctx.db_pool)
            .await
            .unwrap();
    assert!(still_exists.is_some());

    let resp = client
        .post(ctx.url(&delete_url))
        .form(&[("authentication_token", authentication_token.as_str())])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());
    let deleted: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE id = $1")
            .bind(target_id)
            .fetch_optional(&ctx.db_pool)
            .await
            .unwrap();
    assert!(deleted.is_none());
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_user_delete_requires_delete_permission(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let target = create_fake_user(ctx, false, false, None).await;
    let viewer = create_fake_user(ctx, true, false, Some(&[Permission::from("user_view")])).await;
    let target_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&target.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();

    let resp = get_login_response(&client, ctx, &viewer).await;
    assert!(resp.status().is_redirection());

    let delete_url = format!(
        "{}/user/{target_id}/delete",
        ctx.settings.application.admin_url
    );
    let resp = client.get(ctx.url(&delete_url)).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let resp = client.post(ctx.url(&delete_url)).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let still_exists: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE id = $1")
            .bind(target_id)
            .fetch_optional(&ctx.db_pool)
            .await
            .unwrap();
    assert!(still_exists.is_some());
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_group_crud_and_delete_cascades_relationships(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    // Group permission changes are superuser-only.
    let operator = create_fake_user(ctx, false, true, None).await;
    let member = create_fake_user(ctx, false, false, None).await;

    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let new_url = format!("{}/group/new", ctx.settings.application.admin_url);
    let authentication_token = get_authentication_token(&client, ctx, &new_url).await;
    let resp = client
        .post(ctx.url(&new_url))
        .form(&[
            ("name", "Editors"),
            ("permissions", "group_view"),
            ("authentication_token", &authentication_token),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());

    let group_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM lahak_groups WHERE name = $1")
        .bind("Editors")
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();
    let group_permissions: Vec<String> = sqlx::query_scalar(
        "SELECT lahak_permissions.name
         FROM lahak_groups_permissions
         JOIN lahak_permissions ON lahak_permissions.id = lahak_groups_permissions.permission_id
         WHERE lahak_groups_permissions.group_id = $1
         ORDER BY lahak_permissions.name",
    )
    .bind(group_id)
    .fetch_all(&ctx.db_pool)
    .await
    .unwrap();
    assert_eq!(group_permissions, ["group_view"]);

    let member_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&member.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    sqlx::query("INSERT INTO lahak_users_groups (user_id, group_id) VALUES ($1, $2)")
        .bind(member_id)
        .bind(group_id)
        .execute(&ctx.db_pool)
        .await
        .unwrap();

    let edit_url = format!("{}/group/{group_id}", ctx.settings.application.admin_url);
    let edit_body = client
        .get(ctx.url(&edit_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(edit_body.contains("name=\"permissions\""));
    assert!(edit_body.contains("data-filtered-select"));
    assert!(edit_body.contains("<option value=\"group_view\" selected>"));
    let authentication_token = get_authentication_token(&client, ctx, &edit_url).await;
    let resp = client
        .post(ctx.url(&edit_url))
        .form(&[
            ("name", "Content Editors"),
            ("permissions", "user_view"),
            ("authentication_token", &authentication_token),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());
    let name: String = sqlx::query_scalar("SELECT name FROM lahak_groups WHERE id = $1")
        .bind(group_id)
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();
    assert_eq!(name, "Content Editors");
    let group_permissions: Vec<String> = sqlx::query_scalar(
        "SELECT lahak_permissions.name
         FROM lahak_groups_permissions
         JOIN lahak_permissions ON lahak_permissions.id = lahak_groups_permissions.permission_id
         WHERE lahak_groups_permissions.group_id = $1
         ORDER BY lahak_permissions.name",
    )
    .bind(group_id)
    .fetch_all(&ctx.db_pool)
    .await
    .unwrap();
    assert_eq!(group_permissions, ["user_view"]);

    let delete_url = format!("{edit_url}/delete");
    let confirmation_body = client
        .get(ctx.url(&delete_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let authentication_token = authentication_token_from_body(&confirmation_body);
    let resp = client
        .post(ctx.url(&delete_url))
        .form(&[("authentication_token", authentication_token.as_str())])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());

    let group_exists: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT id FROM lahak_groups WHERE id = $1")
            .bind(group_id)
            .fetch_optional(&ctx.db_pool)
            .await
            .unwrap();
    assert!(group_exists.is_none());
    let user_group_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM lahak_users_groups WHERE group_id = $1")
            .bind(group_id)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    let group_permission_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM lahak_groups_permissions WHERE group_id = $1")
            .bind(group_id)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    assert_eq!(user_group_count, 0);
    assert_eq!(group_permission_count, 0);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_list_requires_view_permission(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, true, false, Some(&[Permission::from("user_add")])).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let list_url = format!("{}/user/", ctx.settings.application.admin_url);
    let resp = client.get(ctx.url(&list_url)).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // The add page is still available to an add-only administrator.
    let new_url = format!("{}/user/new", ctx.settings.application.admin_url);
    let resp = client.get(ctx.url(&new_url)).send().await.unwrap();
    assert!(resp.status().is_success());
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_user_add_cannot_create_superuser_without_superuser_actor(
    ctx: &mut TestContext,
) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, true, false, Some(&[Permission::from("user_add")])).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let username = format!("escalate-{}", uuid::Uuid::new_v4());
    let email = format!("{username}@example.com");
    let new_url = format!("{}/user/new", ctx.settings.application.admin_url);
    let authentication_token = get_authentication_token(&client, ctx, &new_url).await;
    let resp = client
        .post(ctx.url(&new_url))
        .form(&[
            ("authentication_token", authentication_token.as_str()),
            ("username", username.as_str()),
            ("email", email.as_str()),
            ("password", "super-secret"),
            ("password_again", "super-secret"),
            ("is_superuser", "true"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let created: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM lahak_users WHERE username = $1")
        .bind(&username)
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();
    assert_eq!(created, 0);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_user_change_cannot_promote_self_to_superuser(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator =
        create_fake_user(ctx, true, false, Some(&[Permission::from("user_change")])).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let operator_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&operator.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    let edit_url = format!("{}/user/{operator_id}", ctx.settings.application.admin_url);
    let authentication_token = get_authentication_token(&client, ctx, &edit_url).await;
    let resp = client
        .post(ctx.url(&edit_url))
        .form(&[
            ("authentication_token", authentication_token.as_str()),
            ("username", operator.username.as_str()),
            ("email", operator.email.as_str()),
            ("is_active", "true"),
            ("is_superuser", "true"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let is_superuser: bool =
        sqlx::query_scalar("SELECT is_superuser FROM lahak_users WHERE id = $1")
            .bind(operator_id)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    assert!(!is_superuser);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_user_change_cannot_reset_superuser_password(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let target = create_fake_user(ctx, false, true, None).await;
    let operator =
        create_fake_user(ctx, true, false, Some(&[Permission::from("user_change")])).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let target_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&target.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    let password_url = format!(
        "{}/user/{target_id}/change-password",
        ctx.settings.application.admin_url
    );
    let resp = client.get(ctx.url(&password_url)).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_group_change_cannot_grant_permissions(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator =
        create_fake_user(ctx, true, false, Some(&[Permission::from("group_change")])).await;
    let group_id: uuid::Uuid =
        sqlx::query_scalar("INSERT INTO lahak_groups (name) VALUES ($1) RETURNING id")
            .bind(format!("locked-{}", uuid::Uuid::new_v4()))
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let edit_url = format!("{}/group/{group_id}", ctx.settings.application.admin_url);
    let authentication_token = get_authentication_token(&client, ctx, &edit_url).await;
    let resp = client
        .post(ctx.url(&edit_url))
        .form(&[
            ("authentication_token", authentication_token.as_str()),
            ("name", "locked-edited"),
            ("permissions", "user_view"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let permission_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM lahak_groups_permissions WHERE group_id = $1")
            .bind(group_id)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    assert_eq!(permission_count, 0);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_cannot_delete_superuser_without_superuser_actor(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let target = create_fake_user(ctx, false, true, None).await;
    let operator =
        create_fake_user(ctx, true, false, Some(&[Permission::from("user_delete")])).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let target_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&target.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    let delete_url = format!(
        "{}/user/{target_id}/delete",
        ctx.settings.application.admin_url
    );
    let resp = client.get(ctx.url(&delete_url)).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_cannot_remove_or_delete_the_last_superuser(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let operator_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&operator.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();

    let edit_url = format!("{}/user/{operator_id}", ctx.settings.application.admin_url);
    let authentication_token = get_authentication_token(&client, ctx, &edit_url).await;
    let resp = client
        .post(ctx.url(&edit_url))
        .form(&[
            ("authentication_token", authentication_token.as_str()),
            ("username", operator.username.as_str()),
            ("email", operator.email.as_str()),
            ("is_active", "true"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    let is_superuser: bool =
        sqlx::query_scalar("SELECT is_superuser FROM lahak_users WHERE id = $1")
            .bind(operator_id)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    assert!(is_superuser);

    let delete_url = format!(
        "{}/user/{operator_id}/delete",
        ctx.settings.application.admin_url
    );
    let resp = client.get(ctx.url(&delete_url)).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_password_form_does_not_reflect_passwords(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let target = create_fake_user(ctx, false, false, None).await;
    let operator =
        create_fake_user(ctx, true, false, Some(&[Permission::from("user_change")])).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let target_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&target.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    let password_url = format!(
        "{}/user/{target_id}/change-password",
        ctx.settings.application.admin_url
    );
    let authentication_token = get_authentication_token(&client, ctx, &password_url).await;
    let resp = client
        .post(ctx.url(&password_url))
        .form(&[
            ("authentication_token", authentication_token.as_str()),
            ("password", "unique-secret-value"),
            ("password_again", "different-value"),
        ])
        .send()
        .await
        .unwrap();
    let body = resp.text().await.unwrap();
    assert!(!body.contains("unique-secret-value"), "{body}");
    assert!(!body.contains("different-value"), "{body}");
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_recent_actions_and_object_history(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let new_url = format!("{}/group/new", ctx.settings.application.admin_url);
    let token = get_authentication_token(&client, ctx, &new_url).await;
    let resp = client
        .post(ctx.url(&new_url))
        .form(&[
            ("name", "History Group"),
            ("authentication_token", token.as_str()),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());

    let group_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM lahak_groups WHERE name = $1")
        .bind("History Group")
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();
    let group_url = format!("{}/group/{group_id}", ctx.settings.application.admin_url);

    let body = client
        .get(ctx.url(&ctx.settings.application.admin_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("Recent actions"), "{body}");
    assert!(body.contains("My actions"), "{body}");
    assert!(body.contains("History Group"), "{body}");
    assert_eq!(body.matches(&format!("href=\"{group_url}\"")).count(), 1);

    let history_url = format!("{group_url}/history");
    let edit_body = client
        .get(ctx.url(&group_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let document = Html::parse_document(&edit_body);
    let heading_link = Selector::parse(".admin-page-heading a").unwrap();
    let history_link = document
        .select(&heading_link)
        .find(|link| link.text().collect::<String>() == "History")
        .expect("missing History link in page heading");
    assert_eq!(
        history_link.value().attr("href"),
        Some(history_url.as_str())
    );
    let actions_selector = Selector::parse(".admin-form-actions a").unwrap();
    assert!(
        !document
            .select(&actions_selector)
            .any(|link| link.text().collect::<String>() == "History"),
        "{edit_body}"
    );
    let body = client
        .get(ctx.url(&history_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        without_bidi_isolates(&body).contains("Change history: History Group"),
        "{body}"
    );
    assert!(body.contains("Date/time"), "{body}");
    assert!(body.contains("Added"), "{body}");
    assert!(body.contains(&operator.username), "{body}");

    let resp = client
        .get(ctx.url(&history_url))
        .header("HX-Request", "true")
        .header("HX-Target", "admin-history-page")
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    let fragment = resp.text().await.unwrap();
    assert!(
        fragment
            .trim_start()
            .starts_with("<div id=\"admin-history-page\""),
        "{fragment}"
    );
    assert!(!fragment.contains("<!doctype html>"), "{fragment}");
    assert!(
        without_bidi_isolates(&fragment).contains("Change history: History Group"),
        "{fragment}"
    );

    let token = get_authentication_token(&client, ctx, &group_url).await;
    let resp = client
        .post(ctx.url(&group_url))
        .form(&[
            ("name", "History Group Renamed"),
            ("authentication_token", token.as_str()),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());

    let body = client
        .get(ctx.url(&ctx.settings.application.admin_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("History Group Renamed"), "{body}");
    assert_eq!(body.matches(&format!("href=\"{group_url}\"")).count(), 2);

    let delete_url = format!("{group_url}/delete");
    let confirmation = client
        .get(ctx.url(&delete_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let token = authentication_token_from_body(&confirmation);
    let resp = client
        .post(ctx.url(&delete_url))
        .form(&[("authentication_token", token.as_str())])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());

    let rows: Vec<(i16, String)> = sqlx::query_as(
        "SELECT action_flag, object_repr FROM lahak_admin_log
         WHERE model_name = 'group' AND object_id = $1
         ORDER BY action_time, id",
    )
    .bind(group_id.to_string())
    .fetch_all(&ctx.db_pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        [
            (1, "History Group".to_owned()),
            (2, "History Group Renamed".to_owned()),
            (3, "History Group Renamed".to_owned()),
        ]
    );

    let body = client
        .get(ctx.url(&ctx.settings.application.admin_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("History Group Renamed"), "{body}");
    // The add and change entries stay linked; the delete entry is unlinked.
    assert_eq!(body.matches(&format!("href=\"{group_url}\"")).count(), 2);
    assert!(
        !body.contains(&format!("href=\"{group_url}/delete\"")),
        "{body}"
    );

    let resp = client.get(ctx.url(&history_url)).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    let hebrew = client
        .get(ctx.url(&ctx.settings.application.admin_url))
        .header(ACCEPT_LANGUAGE, "he")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(hebrew.contains("פעולות אחרונות"), "{hebrew}");
    assert!(hebrew.contains("הפעולות שלי"), "{hebrew}");
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_recent_actions_are_per_user(ctx: &mut TestContext) {
    let first_client = get_client(true, Some(Policy::none()));
    let first = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&first_client, ctx, &first).await;
    assert!(resp.status().is_redirection());

    let new_url = format!("{}/group/new", ctx.settings.application.admin_url);
    let token = get_authentication_token(&first_client, ctx, &new_url).await;
    let resp = first_client
        .post(ctx.url(&new_url))
        .form(&[
            ("name", "First Operator Group"),
            ("authentication_token", token.as_str()),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());

    let second_client = get_client(true, Some(Policy::none()));
    let second = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&second_client, ctx, &second).await;
    assert!(resp.status().is_redirection());

    let first_body = first_client
        .get(ctx.url(&ctx.settings.application.admin_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(first_body.contains("First Operator Group"), "{first_body}");

    let second_body = second_client
        .get(ctx.url(&ctx.settings.application.admin_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        !second_body.contains("First Operator Group"),
        "{second_body}"
    );
    assert!(second_body.contains("None available"), "{second_body}");
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_history_access_follows_view_or_change_permission(ctx: &mut TestContext) {
    let target = create_fake_user(ctx, false, false, None).await;
    let target_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&target.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    sqlx::query(
        "INSERT INTO lahak_admin_log (user_id, model_name, object_id, object_repr, action_flag)
         SELECT id, 'user', $1, $2, 2 FROM lahak_users WHERE username = $3",
    )
    .bind(target_id.to_string())
    .bind(&target.username)
    .bind(&target.username)
    .execute(&ctx.db_pool)
    .await
    .unwrap();
    let history_url = format!(
        "{}/user/{target_id}/history",
        ctx.settings.application.admin_url
    );

    let viewer_client = get_client(true, Some(Policy::none()));
    let viewer = create_fake_user(ctx, true, false, Some(&[Permission::from("user_view")])).await;
    let resp = get_login_response(&viewer_client, ctx, &viewer).await;
    assert!(resp.status().is_redirection());
    let resp = viewer_client
        .get(ctx.url(&history_url))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(body.contains("Changed"), "{body}");
    assert!(body.contains(&target.username), "{body}");

    let editor_client = get_client(true, Some(Policy::none()));
    let editor = create_fake_user(ctx, true, false, Some(&[Permission::from("user_change")])).await;
    let resp = get_login_response(&editor_client, ctx, &editor).await;
    assert!(resp.status().is_redirection());
    let resp = editor_client
        .get(ctx.url(&history_url))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());

    let other_client = get_client(true, Some(Policy::none()));
    let other = create_fake_user(ctx, true, false, Some(&[Permission::from("group_view")])).await;
    let resp = get_login_response(&other_client, ctx, &other).await;
    assert!(resp.status().is_redirection());
    let resp = other_client
        .get(ctx.url(&history_url))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_history_survives_user_deletion(ctx: &mut TestContext) {
    let actor = create_fake_user(ctx, false, true, None).await;
    let target = create_fake_user(ctx, false, false, None).await;
    let actor_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
        .bind(&actor.username)
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();
    let target_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&target.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    sqlx::query(
        "INSERT INTO lahak_admin_log (user_id, model_name, object_id, object_repr, action_flag)
         VALUES ($1, 'user', $2, $3, 2)",
    )
    .bind(actor_id)
    .bind(target_id.to_string())
    .bind(&target.username)
    .execute(&ctx.db_pool)
    .await
    .unwrap();

    sqlx::query("DELETE FROM lahak_users WHERE id = $1")
        .bind(actor_id)
        .execute(&ctx.db_pool)
        .await
        .unwrap();

    let (user_id, object_repr): (Option<uuid::Uuid>, String) = sqlx::query_as(
        "SELECT user_id, object_repr FROM lahak_admin_log
         WHERE model_name = 'user' AND object_id = $1",
    )
    .bind(target_id.to_string())
    .fetch_one(&ctx.db_pool)
    .await
    .unwrap();
    assert!(user_id.is_none(), "history should survive user deletion");
    assert_eq!(object_repr, target.username);

    let client = get_client(true, Some(Policy::none()));
    let viewer = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &viewer).await;
    assert!(resp.status().is_redirection());
    let history_url = format!(
        "{}/user/{target_id}/history",
        ctx.settings.application.admin_url
    );
    let body = client
        .get(ctx.url(&history_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("Unknown user"), "{body}");
    assert!(body.contains("Changed"), "{body}");
}

struct ViewOnSiteAdmin;

const VIEW_ON_SITE_META: AdminMeta = AdminMeta::builder("viewonitem")
    .verbose_name("View On Item")
    .verbose_name_plural("View On Items")
    .group_title("Tests")
    .list_columns(&["name"])
    .build();

#[derive(
    Default,
    lahak::serde::Deserialize,
    lahak::CsrfProtected,
    lahak::LahakForm,
    lahak::validator::Validate,
)]
#[serde(crate = "lahak::serde", default)]
#[validate(crate = "lahak::validator")]
struct ViewOnSiteForm {
    authentication_token: String,
    #[validate(length(min = 1, max = 5))]
    name: String,
    #[serde(skip)]
    _form_errors: Option<lahak::core::forms::FormErrors>,
}

#[lahak::async_trait]
impl AdminForm for ViewOnSiteForm {
    async fn submit(
        &self,
        _state: &AppState,
        _id: Option<&str>,
    ) -> Result<AdminSubmitResult, AdminError> {
        Ok(AdminSubmitResult::without_id(self.name.clone()))
    }
}

#[lahak::async_trait]
impl AdminCrudModule for ViewOnSiteAdmin {
    const META: &'static AdminMeta = &VIEW_ON_SITE_META;
    type AddForm = ViewOnSiteForm;
    type EditForm = ViewOnSiteForm;

    async fn get_list(
        _state: &AppState,
        _query: &ListQuery,
        _request: &Request,
    ) -> Result<ListPage, AdminError> {
        Ok(ListPage::new(Vec::new(), 0))
    }

    async fn get_add_form(_state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        Ok(Some(ViewOnSiteForm::default()))
    }

    async fn get_edit_form(
        _state: &AppState,
        _meta: &TemplateMeta,
        _id: &str,
    ) -> Result<Option<Self::EditForm>, AdminError> {
        Ok(Some(ViewOnSiteForm {
            name: "persisted".to_owned(),
            ..ViewOnSiteForm::default()
        }))
    }

    async fn view_on_site_url(
        state: &AppState,
        _meta: &TemplateMeta,
        id: &str,
        form: Option<&Self::EditForm>,
    ) -> Result<Option<Url>, AdminError> {
        let item_id = form
            .map(|form| form.name.as_str())
            .filter(|name| !name.is_empty())
            .unwrap_or(id);
        state
            .urls
            .reverse("viewsite:item_detail", url_args!("item_id" => item_id))
            .map(Some)
            .map_err(AdminError::internal)
    }
}

#[tokio::test]
async fn test_admin_view_on_site_link() {
    let mut ctx = test_context_with_registrations(|registrations| {
        let routes = Router::new().route(
            "/items/{item_id}",
            lahak::axum::routing::get(|| async { "item" }),
        );
        let url_routes = RouteManifest::new().route("item_detail", "/items/{item_id}");
        registrations.push(
            AppRegistration::new("viewsite", "", routes)
                .with_url_routes(url_routes)
                .with_admin_module(lahak::admin::crud::<ViewOnSiteAdmin>()),
        );
    })
    .await;
    let client = get_client(true, Some(Policy::none()));
    let operator = create_fake_user(&mut ctx, false, true, None).await;
    let resp = get_login_response(&client, &mut ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let admin_url = ctx.settings.application.admin_url.clone();
    let edit_url = format!("{admin_url}/viewonitem/42");
    let body = client
        .get(ctx.url(&edit_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let token = authentication_token_from_body(&body);
    let document = Html::parse_document(&body);
    let selector = Selector::parse(".admin-page-heading a.admin-view-on-site").unwrap();
    let link = document
        .select(&selector)
        .next()
        .expect("missing view-on-site link in page heading");
    assert_eq!(link.text().collect::<String>(), "View on site");
    assert_eq!(link.value().attr("href"), Some("/items/persisted"));
    assert_eq!(link.value().attr("hx-boost"), Some("false"));
    let actions_selector = Selector::parse(".admin-form-actions a.admin-view-on-site").unwrap();
    assert!(document.select(&actions_selector).next().is_none());

    let new_url = format!("{admin_url}/viewonitem/new");
    let body = client
        .get(ctx.url(&new_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!body.contains("admin-view-on-site"), "{body}");

    let group_id: uuid::Uuid =
        sqlx::query_scalar("INSERT INTO lahak_groups (name) VALUES ('No View Link') RETURNING id")
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    let group_url = format!("{admin_url}/group/{group_id}");
    let body = client
        .get(ctx.url(&group_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!body.contains("admin-view-on-site"), "{body}");

    let resp = client
        .post(ctx.url(&edit_url))
        .form(&[
            ("authentication_token", token.as_str()),
            ("name", "submitted"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(body.contains("admin-view-on-site"), "{body}");
    assert!(body.contains("href=\"/items/42\""), "{body}");

    let token = authentication_token_from_body(&body);
    let resp = client
        .post(ctx.url(&edit_url))
        .header("HX-Request", "true")
        .header("HX-Target", "admin-model-form")
        .form(&[
            ("authentication_token", token.as_str()),
            ("name", "submitted"),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(
        body.trim_start()
            .starts_with("<form id=\"admin-model-form\""),
        "{body}"
    );
    assert!(!body.contains("admin-view-on-site"), "{body}");
}
