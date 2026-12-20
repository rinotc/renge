use crate::{
    models::User,
    tenant::{Membership, Policy},
    usecases::registration,
};
use adapters_sqlite::registration::SqliteRegistrations;
use domains_event::calendar::today;
use laravel::{db, prelude::*};
use libs_clock::clock::SystemClock;

/// Dry run for a scheduler, scoped to a named administrator and one organization.
#[laravel::console::command("renge:remind")]
pub async fn daily(org: i64, admin: u64) -> laravel::Result<()> {
    db::transaction(async |_| {
        let user = User::find_or_fail(admin).await?;
        let scope = Membership::load(&user, org).await?;
        user.authorize(Policy::admin, &scope).await?;
        let today = today(&SystemClock::new());
        let rows = adapters_sqlite::events::upcoming(org, &today.to_string()).await?;
        for event in rows {
            registration::remind(&SqliteRegistrations, org, &event, today).await?;
        }
        Ok(())
    })
    .await
}
