//! Transport for a future opt-in LINE channel. No production route invokes it.
use laravel::http::client;
use serde_json::json;
pub async fn push(
    token: &str,
    recipient: &str,
    message: &str,
    retry_key: uuid::Uuid,
) -> laravel::Result<()> {
    let key = retry_key.to_string();
    client::post("https://api.line.me/v2/bot/message/push")
        .token(token)
        .header("X-Line-Retry-Key", &key)
        .json(json!({"to":recipient,"messages":[{"type":"text","text":message}]}))
        .await?
        .ensure_successful()?;
    Ok(())
}
