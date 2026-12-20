use async_trait::async_trait;
use chrono::NaiveDate;
use domains_event::schedule::{Event, window};

pub struct Applicant<'a> {
    pub uid: u64,
    pub name: &'a str,
    pub email: &'a str,
}

#[async_trait]
pub trait RegistrationRepository {
    type Error;
    async fn attendance(&self, event: &Event, uid: u64) -> Result<Option<String>, Self::Error>;
    async fn save(
        &self,
        event: &Event,
        applicant: Applicant<'_>,
        attendance: &str,
    ) -> Result<(), Self::Error>;
    async fn record_reminders(
        &self,
        event: &Event,
        day: NaiveDate,
        message: &str,
    ) -> Result<(), Self::Error>;
}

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
