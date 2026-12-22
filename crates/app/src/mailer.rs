//! Gửi email qua SMTP (lettre). Chưa cấu hình SMTP thì trả `Ok(false)` để nơi gọi tự xử lý.

use crate::state::AppState;
use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

pub async fn send(st: &AppState, to: &str, subject: &str, body: &str) -> anyhow::Result<bool> {
    let Some(smtp) = &st.config.smtp else {
        return Ok(false);
    };
    let msg = Message::builder()
        .from(smtp.from.parse()?)
        .to(to.parse()?)
        .subject(subject)
        .header(ContentType::TEXT_PLAIN)
        .body(body.to_string())?;
    let mailer = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&smtp.host)?
        .port(smtp.port)
        .credentials(Credentials::new(smtp.user.clone(), smtp.pass.clone()))
        .build();
    mailer.send(msg).await?;
    Ok(true)
}
