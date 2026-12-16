use crate::models::User;
use laravel::{
    auth::{
        Auth,
        social::{self, Provider},
    },
    db,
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
    let id = db::query!("SELECT uid FROM google_accounts WHERE subject={subject}")
        .scalar::<u64>()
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
    let uid = db::query!("SELECT id FROM users WHERE email={email}")
        .scalar::<u64>()
        .await?
        .or_abort(404)?;
    db::query!("INSERT INTO google_accounts(subject,uid) VALUES({subject},{uid})")
        .insert()
        .await?;
    Ok(())
}
