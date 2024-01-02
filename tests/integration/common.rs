use lahak::core::configuration::{get_configuration, Settings};
use lahak::core::telemetry::{get_subscriber, init_subscriber};
use lahak::server::get_listener_and_application;
use once_cell::sync::Lazy;
use test_context::AsyncTestContext;

static TRACING: Lazy<()> = Lazy::new(|| {
    let filter = if std::env::var("TEST_LOG").is_ok() {
        "debug"
    } else {
        ""
    };
    let subscriber = get_subscriber(filter.into());
    init_subscriber(subscriber);
});

pub struct TestContext {
    pub url: String,
    pub settings: Settings,
}

/// Get the configuartion for the application, ovveriding some settings for the tests
pub fn get_tests_configuration() -> Settings {
    Lazy::force(&TRACING);
    let mut c = get_configuration(&None).expect("Failed to read configuration");
    c.application.port = 0; // random OS port
    c.application.host = "127.0.0.1".into();
    c
}

/// Spawn the axum app with the desired configuration, returns the
/// URL for the launched host
pub async fn spawn_test_app(configuration: &Settings) -> String {
    let (listener, app) = get_listener_and_application(&configuration).await;
    let port = listener.local_addr().unwrap().port();

    tokio::spawn(async move {
        axum::serve(listener, app.into_make_service())
            .await
            .unwrap();
    });

    format!("http://127.0.0.1:{port}")
}

#[async_trait::async_trait]
impl AsyncTestContext for TestContext {
    async fn setup() -> TestContext {
        let settings = get_tests_configuration();
        let url = spawn_test_app(&settings).await;
        TestContext { url, settings }
    }
}
