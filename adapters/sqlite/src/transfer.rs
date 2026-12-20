use crate::{events, tasks};
use async_trait::async_trait;
use domains_event::repositories::ScheduleRepository;
use domains_event::{
    schedule::Event,
    task::{Role, Task},
};
use laravel::db;

pub struct SqliteSchedule;
#[async_trait]
impl ScheduleRepository for SqliteSchedule {
    type Error = laravel::Error;
    async fn event(&self, org: i64, id: &str) -> laravel::Result<Option<Event>> {
        events::find(org, id).await
    }
    async fn tasks(&self, org: i64, id: &str) -> laravel::Result<Vec<Task>> {
        tasks::list(org, id).await
    }
    async fn roles(&self, org: i64, year: i32) -> laravel::Result<Vec<Role>> {
        tasks::roles(org, year).await
    }
    async fn claim(&self, org: i64, uid: u64, nonce: &str) -> laravel::Result<bool> {
        Ok(
            db::query!("INSERT OR IGNORE INTO runs VALUES({org},{uid},{nonce})")
                .update()
                .await?
                != 0,
        )
    }
    async fn copy(&self, event: &Event, items: &[Task], uid: u64) -> laravel::Result<()> {
        events::save(event, true).await?;
        for task in items {
            tasks::insert(task, event.org, uid, &event.id).await?;
        }
        Ok(())
    }
    async fn reschedule(&self, event: &Event, items: &[Task]) -> laravel::Result<()> {
        events::save(event, false).await?;
        let org = event.org;
        let id = &event.id;
        for task in items {
            let key = &task.id;
            let due = &task.due;
            db::query!("UPDATE tasks SET due={due} WHERE org={org} AND event={id} AND id={key} AND anchor!='固定' AND state!='完了'").update().await?;
        }
        Ok(())
    }
    async fn assignable(&self, org: i64, uid: u64) -> laravel::Result<bool> {
        Ok(tasks::members(org)
            .await?
            .iter()
            .any(|member| member.uid == uid))
    }
}
