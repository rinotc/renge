use crate::{
    schedule::Event,
    task::{Role, Task},
};
use async_trait::async_trait;
use chrono::NaiveDate;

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

#[async_trait]
pub trait ScheduleRepository: Sync {
    type Error;
    async fn event(&self, org: i64, id: &str) -> Result<Option<Event>, Self::Error>;
    async fn tasks(&self, org: i64, id: &str) -> Result<Vec<Task>, Self::Error>;
    async fn roles(&self, org: i64, year: i32) -> Result<Vec<Role>, Self::Error>;
    async fn claim(&self, org: i64, uid: u64, nonce: &str) -> Result<bool, Self::Error>;
    async fn copy(&self, event: &Event, tasks: &[Task], uid: u64) -> Result<(), Self::Error>;
    async fn reschedule(&self, event: &Event, tasks: &[Task]) -> Result<(), Self::Error>;
    async fn assignable(&self, org: i64, uid: u64) -> Result<bool, Self::Error>;
}
