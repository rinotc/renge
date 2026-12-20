use adapters_laravel::web;
pub use adapters_laravel::{line, models};
pub mod testing;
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
        .with_commands(|commands, _| {
            commands.discover(adapters_laravel::CRATE_NAME);
        })
        .with_auth(|a, _| {
            a.discover(adapters_laravel::CRATE_NAME);
            a.session::<model::Users<models::User>>();
        })
        .with_routing(|r, _| {
            r.web(web::routes).health("/up");
        })
}
