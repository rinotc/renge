mod access;
mod events;
mod google;
mod handover;
mod invites;
mod members;
mod people;
mod registration;
mod sharing;
mod system;
mod tasks;
mod transfer;
mod workspace;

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
    r.post("/recovery", access::recover);
    r.get("/auth/google", google::start);
    r.get("/auth/google/callback", google::callback);
    r.middleware(Authenticate).group(|r| {
        r.post("/logout", logout);
        r.get("/verify", access::challenge);
        r.post("/verify", access::verify);
        r.middleware(access::guard).group(|r| {
            for path in [
                "/",
                "/events",
                "/tasks",
                "/tasks/all",
                "/operations",
                "/planning/create",
                "/organization",
                "/organization/roles",
                "/organization/rollover",
                "/organization/templates",
            ] {
                r.get(path, workspace::index);
            }
            crate::mcp::web(r);
            r.get("/system", system::index);
            r.get("/system/organizations", system::organizations);
            r.get("/system/organizations/new", system::new_org);
            r.get("/system/organizations/{id}", system::organization);
            r.get("/system/users", system::users);
            r.get("/system/users/{id}", system::account);
            r.get("/system/notices", system::notices);
            r.get("/system/notices/new", system::new_notice);
            r.get("/system/notices/{id}", system::notice);
            r.get("/system/audit-logs", system::history);
            r.post("/system/tenants", system::store);
            r.post("/system/change", system::change);
            r.get("/groups", crate::tenant::choices);
            r.get("/members", members::index);
            r.post("/members", members::set);
            r.post("/members/invite", invites::manage);
            r.post("/join/preview", invites::preview);
            r.post("/join", invites::accept);
            r.post("/groups", crate::tenant::select);
            r.post("/events", events::store);
            r.post("/organization/templates", events::template);
            r.post("/roles", tasks::assign);
            r.get("/shares", sharing::index);
            r.post("/shares", sharing::update);
            r.post("/events/{id}/apply", registration::apply);
            r.post("/events/{id}/reviews", handover::save);
            r.post("/events/{id}/tasks", tasks::update);
            r.post("/events/{id}/edit", events::edit);
            r.post("/copy", transfer::preview);
            r.post("/confirm", transfer::confirm);
            for path in [
                "/events/{id}",
                "/events/{id}/tasks",
                "/events/{id}/participants",
                "/events/{id}/payments",
                "/events/{id}/reviews",
                "/events/{id}/settings",
            ] {
                r.get(path, events::show);
            }
            r.post("/events/{id}/delete", events::destroy);
            r.post("/events/{id}/participants", people::update);
        });
    });
}
#[laravel::auth::page(login)]
async fn login_form() -> View {
    view(
        "login",
        data! {google=>google::enabled(),local=>access::local_password()},
    )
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
async fn login(
    auth: Auth<User>,
    session: Session,
    form: Valid<Login>,
) -> laravel::Result<Redirect> {
    if !access::local_password() {
        return Err(laravel::abort(403));
    }
    let user = auth
        .attempt(&form.email, &form.password)
        .throttle(Limit::per_minute(5))
        .await?;
    access::signed_in(auth, session, user.id, "開発用パスワード").await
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
