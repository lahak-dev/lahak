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
    pub address: String,
    pub settings: Settings,
}

#[async_trait::async_trait]
impl AsyncTestContext for TestContext {
    async fn setup() -> TestContext {
        Lazy::force(&TRACING);
        let configuration = {
            let mut c = get_configuration(&None).expect("Failed to read configuration");
            c.application.port = 0; // random OS port
            c.application.host = "127.0.0.1".into();
            c
        };

        let (listener, app) = get_listener_and_application(&configuration).await;
        let port = listener.local_addr().unwrap().port();

        tokio::spawn(async move {
            axum::serve(listener, app.into_make_service())
                .await
                .unwrap();
        });

        TestContext {
            address: format!("http://127.0.0.1:{port}"),
            settings: configuration,
        }
    }
}
