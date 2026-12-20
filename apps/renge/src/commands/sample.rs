use crate::{calendar::*, models::User};
use laravel::{console::command, db, model::create, prelude::*};
use uuid::Uuid;
/// Development only. Creates a separate organization with fictitious records.
#[command("renge:sample")]
pub async fn sample(email: String) -> laravel::Result<()> {
    if !laravel::config().app.env.is_local() {
        return Err(laravel::abort(403));
    }
    let uid = adapters_sqlite::accounts::by_email(&email)
        .await?
        .or_abort(404)?;
    let year = fiscal(today(&libs_clock::clock::SystemClock::new()));
    db::transaction(async |_| {
        let org = adapters_sqlite::accounts::create_group("開発用・架空道院")
            .await?
            .or_abort(500)?;
        let pw = Uuid::new_v4().to_string();
        let staff = create!(User {
            name: "架空 花子",
            email: "sample-hanako@example.invalid",
            password: &pw
        })
        .await?
        .id;
        adapters_sqlite::sample::seed(org, uid, staff, year).await
    })
    .await
}
