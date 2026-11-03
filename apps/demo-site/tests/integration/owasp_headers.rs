use crate::common::{
    configure_database, drop_test_database, get_tests_configuration, spawn_test_app,
};
use lahak_demo::core::http::owasp_headers;

#[tokio::test]
async fn security_headers_added_in_production() {
    // we do it manually here, not via TestContext, to override settings
    let mut settings = get_tests_configuration();
    settings.application.production = true;

    let db_pool = configure_database(&settings.database).await;
    let (url, server_handle) = spawn_test_app(&settings).await;
    let resp = reqwest::get(format!("{url}/")).await.unwrap();

    let headers = owasp_headers::headers();

    let resp_headers = resp.headers();

    for (header, value) in headers {
        assert_eq!(
            resp_headers.get(header.unwrap().as_str()).unwrap(),
            value.to_str().unwrap()
        );
    }

    drop_test_database(&settings.database, db_pool, server_handle).await;
}
