use crate::usecases::registration::{self, RegistrationError};
use adapters_sqlite::registration::SqliteRegistrations;
use domains_event::repositories::{Applicant, RegistrationRepository};
use domains_event::schedule::window;

use crate::{
    calendar::today,
    handlers::events::{Event, find},
    models::User,
    tenant::Scope,
};
use laravel::{db, prelude::*};
use libs_clock::clock::SystemClock;
use serde::Serialize;
impl From<RegistrationError<laravel::Error>> for laravel::Error {
    fn from(error: RegistrationError<laravel::Error>) -> Self {
        match error {
            RegistrationError::Closed => laravel::abort(409),
            RegistrationError::InvalidAnswer => laravel::abort(400),
            RegistrationError::Storage(error) => error,
        }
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
        .await?;
        Ok(Redirect::to(format!("/events/{id}#apply")))
    })
    .await
}
/// Record only test deliveries, atomically and once per JST day across processes.
pub async fn remind(org: i64, e: &Event) -> laravel::Result<()> {
    registration::remind(&SqliteRegistrations, org, e, today(&SystemClock::new()))
        .await
        .map_err(Into::into)
}
