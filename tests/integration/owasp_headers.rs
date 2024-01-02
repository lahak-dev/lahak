use crate::common::{get_tests_configuration, spawn_test_app};
use lahak::owasp_headers;

#[tokio::test]
async fn security_headers_added_in_production() {
    // we do it manually here, not via TestContext, to override settings
    let mut settings = get_tests_configuration();
    settings.application.production = true;

    let url = spawn_test_app(&settings).await;
    let resp = reqwest::get(format!("{url}/")).await.unwrap();

    let headers = owasp_headers::headers();

    let resp_headers = resp.headers();

    for (header, value) in headers {
        assert_eq!(
            resp_headers
                .get(header.unwrap().as_str())
                .unwrap()
                .to_str()
                .unwrap(),
            value.to_str().unwrap()
        );
    }
}
