use chrono::NaiveDate;
use domains_event::repositories::{Applicant, RegistrationRepository};
use domains_event::schedule::{Event, window};

pub enum RegistrationError<E> {
    Closed,
    InvalidAnswer,
    Storage(E),
}

pub async fn apply<R: RegistrationRepository>(
    repo: &R,
    event: &Event,
    applicant: Applicant<'_>,
    attendance: &str,
    day: NaiveDate,
) -> Result<(), RegistrationError<R::Error>> {
    if !window(event, day).1 {
        return Err(RegistrationError::Closed);
    }
    if !matches!(attendance, "attending" | "declined") {
        return Err(RegistrationError::InvalidAnswer);
    }
    repo.save(event, applicant, attendance)
        .await
        .map_err(RegistrationError::Storage)
}

pub async fn remind<R: RegistrationRepository>(
    repo: &R,
    org: i64,
    event: &Event,
    day: NaiveDate,
) -> Result<(), RegistrationError<R::Error>> {
    if event.org != org || !window(event, day).1 {
        return Err(RegistrationError::Closed);
    }
    let message = format!("{} の出欠をお知らせください。", event.title);
    repo.record_reminders(event, day, &message)
        .await
        .map_err(RegistrationError::Storage)
}
