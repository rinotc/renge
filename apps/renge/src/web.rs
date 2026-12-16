use crate::models::User;
use laravel::{
    auth::{Auth, Authenticate},
    hash::Password,
    prelude::*,
    rate_limit::Limit,
    view::View,
};
pub fn routes(r: &mut Router) {
    r.get("/login", login_form);
    r.post("/login", login);
    r.get("/auth/google", crate::google::start);
    r.get("/auth/google/callback", crate::google::callback);
    r.middleware(Authenticate).group(|r| {
        r.get("/", crate::events::index);
        r.get("/groups", crate::tenant::choices);
        r.get("/members", crate::members::index);
        r.post("/members", crate::members::set);
        r.post("/groups", crate::tenant::select);
        r.post("/events", crate::events::store);
        r.post("/roles", crate::tasks::assign);
        r.get("/shares", crate::sharing::index);
        r.post("/shares", crate::sharing::update);
        r.post("/events/{id}/apply", crate::registration::apply);
        r.post("/events/{id}/reviews", crate::handover::save);
        r.post("/events/{id}/tasks", crate::tasks::update);
        r.post("/events/{id}/edit", crate::events::edit);
        r.post("/copy", crate::transfer::preview);
        r.post("/confirm", crate::transfer::confirm);
        r.get("/events/{id}", crate::events::show);
        r.post("/events/{id}/delete", crate::events::destroy);
        r.post("/events/{id}/participants", crate::people::update);
        r.post("/logout", logout);
    });
}
#[laravel::auth::page(login)]
async fn login_form() -> View {
    view("login", data! {google=>crate::google::enabled()})
}
#[laravel::input]
#[validate(anyone)]
struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
}
async fn login(auth: Auth<User>, form: Valid<Login>) -> laravel::Result<Redirect> {
    auth.attempt(&form.email, &form.password)
        .throttle(Limit::per_minute(5))
        .await?;
    Ok(Redirect::to("/groups"))
}
async fn logout(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;
    Ok(Redirect::to("/login"))
}

/// Keep access logs independent of the local-only Laravel request summary.
#[laravel::http::middleware]
pub async fn access_log(
    id: laravel::http::RequestId,
    request: Request,
    next: laravel::http::Next,
) -> Response {
    let started = std::time::Instant::now();
    tracing::info!(request_id=%id,method=%request.method(),path=request.path(),
        host=%request.host(),ip=%request.ip(),user_agent=request.header("user-agent").unwrap_or(""),"request");
    let response = next.run(request).await;
    tracing::info!(request_id=%id,status=response.status().as_u16(),elapsed_ms=started.elapsed().as_millis() as u64,"response");
    response.with_header("cache-control", "private, no-store")
}
