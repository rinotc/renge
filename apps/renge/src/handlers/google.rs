use crate::models::User;
use adapters_sqlite::accounts;
use laravel::{
    auth::{
        Auth,
        social::{self, Provider},
    },
    prelude::*,
};
use laravel::{db, model::create};
use uuid::Uuid;
pub fn enabled() -> bool {
    laravel::config().social.client("google").is_some()
}
pub async fn start() -> laravel::Result<Redirect> {
    if !enabled() {
        return Err(laravel::abort(404));
    }
    social::redirect(Provider::GOOGLE)
}
pub async fn callback(auth: Auth<User>, session: Session) -> laravel::Result<Redirect> {
    if !enabled() {
        return Err(laravel::abort(404));
    }
    let profile = social::user(Provider::GOOGLE).await?;
    if profile.raw["exp"].as_i64().unwrap_or(0) <= chrono::Utc::now().timestamp() {
        return Err(laravel::abort(403));
    }
    let email = profile
        .verified_email()
        .or_abort(403)?
        .trim()
        .to_lowercase();
    let id = resolve(&profile.id, &email, profile.name.as_deref()).await?;
    let user = User::find_or_fail(id).await?;
    auth.login(&user).await?;
    super::access::signed_in(auth, session, id, "Google").await
}

async fn resolve(subject: &str, email: &str, name: Option<&str>) -> laravel::Result<u64> {
    if subject.is_empty() || email.is_empty() {
        return Err(laravel::abort(403));
    }
    db::transaction(async |_| {
        if let Some(uid) = accounts::google_user(subject).await? {
            let user = User::find_or_fail(uid).await?;
            if user.email != email {
                return Err(laravel::abort(403));
            }
            return Ok(uid);
        }
        if accounts::by_email(email).await?.is_some() {
            return Err(laravel::abort(409));
        }
        let name = name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(email);
        // The framework requires a password hash. No password is issued to the user.
        let unused = Uuid::new_v4().to_string();
        let uid = create!(User {
            name: name,
            email: email,
            email_verified_at: laravel::now(),
            password: &unused
        })
        .await?
        .id;
        accounts::link_google(subject, uid).await?;
        Ok(uid)
    })
    .await
}
