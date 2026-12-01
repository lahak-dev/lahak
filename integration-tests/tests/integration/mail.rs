use lahak_demo::core::mail::EmailMessage;
use test_context::test_context;

use crate::common::TestContext;

#[test_context(TestContext)]
#[tokio::test]
async fn test_mailer_captures_outgoing_email(ctx: &mut TestContext) {
    let message = EmailMessage::builder()
        .to("user@example.com")
        .subject("Registration")
        .text("Confirm your account")
        .html("<p>Confirm your account</p>")
        .build()
        .unwrap();

    ctx.mailers.default().send(message).await.unwrap();

    assert_eq!(ctx.inbox.len(), 1);
    let messages = ctx.inbox.messages();
    assert_eq!(messages[0].subject(), "Registration");
    assert_eq!(messages[0].to()[0].address(), "user@example.com");
    assert_eq!(
        messages[0].from().map(|from| from.address()),
        Some("tests@example.com".to_owned())
    );
    assert!(messages[0].body_contains("Confirm your account"));
}
