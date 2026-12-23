use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// Create a fresh application for tests, reading `.env.testing` or `.env` with the overrides below.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("APP_DEBUG", "true"),
            ("BCRYPT_ROUNDS", "4"),
            ("BROADCAST_CONNECTION", "discard"),
            ("CACHE_STORE", "memory"),
            ("FEATURE_STORE", "memory"),
            ("INERTIA_SSR", "false"),
            ("MAIL_MAILER", "log"),
            ("OTEL_SDK_DISABLED", "true"),
            ("QUEUE_CONNECTION", "sync"),
            ("SEARCH_ENGINE", "database"),
            ("SESSION_DRIVER", "memory"),
            ("SMS_SENDER", "log"),
            ("WORKFLOW_STORE", "memory"),
        ])
        .refresh_database()
}

/// Set fixture fields through the same normalized repository used by event creation.
pub async fn linked_field(org: i64, id: &str, key: &str, value: String) -> laravel::Result<()> {
    let mut event = adapters_sqlite::events::find(org, id)
        .await?
        .expect("fixture event");
    let mut field = domains_event::fields::catalog()
        .into_iter()
        .find(|f| f.key.as_deref() == Some(key))
        .expect("fixture field");
    field.values = vec![value];
    if let Some(old) = event.fields.iter_mut().find(|f| f.key == field.key) {
        *old = field;
    } else {
        event.fields.push(field);
    }
    adapters_sqlite::events::save(&event, false).await
}
