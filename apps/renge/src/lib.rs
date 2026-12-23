mod commands;
mod handlers;
mod mcp;
pub mod models;
mod presenters;
mod tenant;
pub mod testing;
mod usecases;

pub use adapters_line as line;
use domains_event::calendar;
use laravel::{Application, foundation::ApplicationBuilder, model};

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(infra_sqlite_migration::migrations())
        .with_middleware(|middleware, _| {
            if std::env::var("RENGE_CADDY").as_deref() == Ok("1") {
                middleware.trust_proxies(["*"]);
            }
            middleware.append(handlers::access_log);
        })
        .with_auth(|a, _| {
            a.session::<model::Users<models::User>>();
        })
        .with_routing(|r, _| {
            r.routes(mcp::routes).web(handlers::routes).health("/up");
        })
}
