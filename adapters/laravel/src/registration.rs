use adapters_sqlite::registration::SqliteRegistrations;
use domains_event::schedule::window;
use usecases_renge::registration::{self, Applicant, RegistrationError, RegistrationRepository};

use crate::{
    calendar::today,
    events::{Event, find},
    models::User,
    tenant::Scope,
};
use laravel::{db, prelude::*};
use libs_clock::clock::SystemClock;
use serde::Serialize;
fn http_error(error: RegistrationError<laravel::Error>) -> laravel::Error {
    match error {
        RegistrationError::Closed => laravel::abort(409),
        RegistrationError::InvalidAnswer => laravel::abort(400),
        RegistrationError::Storage(error) => error,
    }
}

#[derive(Serialize)]
pub struct Registration {
    open: bool,
    deadline: Option<String>,
    attendance: Option<String>,
}
pub async fn info(s: &Scope, e: &Event) -> laravel::Result<Registration> {
    let attendance = SqliteRegistrations.attendance(e, s.uid).await?;
    let (deadline, open) = window(e, today(&SystemClock::new()));
    Ok(Registration {
        open,
        deadline,
        attendance,
    })
}
#[laravel::input]
struct Answer {
    attendance: String,
}
pub async fn apply(
    user: Authenticated<User>,
    Params(id): Params<String>,
    req: Request,
) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let s = crate::tenant::Membership::write(&user, &req).await?;

        let event = find(s.org, &id).await?;
        let applicant = Applicant {
            uid: s.uid,
            name: &user.name,
            email: &user.email,
        };
        let answer = req.parse::<Answer>()?;
        registration::apply(
            &SqliteRegistrations,
            &event,
            applicant,
            &answer.attendance,
            today(&SystemClock::new()),
        )
        .await
        .map_err(http_error)?;
        Ok(Redirect::to(format!("/events/{id}")))
    })
    .await
}
/// Record only test deliveries, atomically and once per JST day across processes.
pub async fn remind(org: i64, e: &Event) -> laravel::Result<()> {
    registration::remind(&SqliteRegistrations, org, e, today(&SystemClock::new()))
        .await
        .map_err(http_error)
}
/// Dry run for a scheduler, scoped to a named administrator and one organization.
#[laravel::console::command("renge:remind")]
pub async fn daily(org: i64, admin: u64) -> laravel::Result<()> {
    db::transaction(async |_| {
        let user = User::find_or_fail(admin).await?;
        let scope = crate::tenant::Membership::load(&user, org).await?;
        user.authorize(crate::tenant::Policy::admin, &scope).await?;
        let today = today(&SystemClock::new()).to_string();
        let rows = adapters_sqlite::events::upcoming(org, &today).await?;
        for event in rows {
            remind(org, &event).await?;
        }
        Ok(())
    })
    .await
}
