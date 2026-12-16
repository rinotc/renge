pub mod models;
pub mod testing;
mod web;
use laravel::{Application, foundation::ApplicationBuilder, model};
laravel::db::migrations!(fn migrations = "database/migrations");
pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_middleware(|middleware, _| {
            if std::env::var("RENGE_CADDY").as_deref() == Ok("1") {
                middleware.trust_proxies(["*"]);
            }
            middleware.append(web::access_log);
        })
        .with_auth(|a, _| {
            a.session::<model::Users<models::User>>();
        })
        .with_routing(|r, _| {
            r.web(web::routes).health("/up");
        })
}

mod calendar;
mod console;
mod events;
mod google;
mod handover;
pub mod line;
mod members;
mod people;
mod registration;
mod sample;
mod sharing;
mod tasks;
mod tenant;
mod transfer;
