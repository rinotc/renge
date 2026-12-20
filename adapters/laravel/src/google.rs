use crate::models::User;
use laravel::{
    auth::{
        Auth,
        social::{self, Provider},
    },
    prelude::*,
};
pub fn enabled() -> bool {
    laravel::config().social.client("google").is_some()
}
pub async fn start() -> laravel::Result<Redirect> {
    if !enabled() {
        return Err(laravel::abort(404));
    }
    social::redirect(Provider::GOOGLE)
}
pub async fn callback(auth: Auth<User>) -> laravel::Result<Redirect> {
    if !enabled() {
        return Err(laravel::abort(404));
    }
    let profile = social::user(Provider::GOOGLE).await?;
    let subject = profile.id;
    let id = adapters_sqlite::accounts::google_user(&subject)
        .await?
        .or_abort(403)?;
    let user = User::find_or_fail(id).await?;
    auth.login(&user).await?;
    Ok(Redirect::to("/groups"))
}
/// Link a pre-verified Google subject to an existing local account.
#[laravel::console::command("renge:google")]
pub async fn link(email: String, subject: String) -> laravel::Result<()> {
    if subject.trim().is_empty() {
        return Err(laravel::abort(400));
    }
    let uid = adapters_sqlite::accounts::by_email(&email)
        .await?
        .or_abort(404)?;
    adapters_sqlite::accounts::link_google(&subject, uid).await
}
