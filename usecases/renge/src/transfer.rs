use async_trait::async_trait;
use domains_event::{
    calendar::recalculate,
    schedule::{Event, roll},
    task::{Role, Task},
};
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize)]
pub struct Preview {
    pub nonce: String,
    pub copy: bool,
    pub uid: u64,
    pub org: i64,
    pub rows: Vec<Row>,
}
#[derive(Serialize, Deserialize)]
pub struct Row {
    pub before: Event,
    pub old: Vec<Task>,
    pub after: Event,
    pub tasks: Vec<Task>,
    pub roles: String,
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

pub enum TransferError<E> {
    Invalid,
    Missing,
    Conflict,
    Forbidden,
    Storage(E),
    Serialization(serde_json::Error),
}
use TransferError::*;

pub fn change(before: Event, after: Event, old: Vec<Task>) -> Row {
    let mut tasks = old.clone();
    for t in &mut tasks {
        t.due = recalculate(
            &t.anchor,
            t.state == "完了",
            t.due.take(),
            after.base(&t.anchor),
            t.offset_days,
        );
    }

    Row {
        before,
        after,
        old,
        tasks,
        roles: String::new(),
    }
}

pub async fn preview<R: ScheduleRepository>(
    repo: &R,
    org: i64,
    ids: Vec<String>,
    months: u32,
) -> Result<Vec<Row>, TransferError<R::Error>> {
    if ids.is_empty() || ids.len() > 100 || months > 120 {
        return Err(Invalid);
    }
    let mut rows = vec![];
    let mut seen = std::collections::HashSet::new();
    for id in ids {
        if !seen.insert(id.clone()) {
            continue;
        }
        let before = repo
            .event(org, &id)
            .await
            .map_err(Storage)?
            .ok_or(Missing)?;
        let after = roll(&before, months);
        if after.year > 2200 {
            return Err(Invalid);
        }
        let old = repo.tasks(org, &id).await.map_err(Storage)?;
        let mut tasks = old.clone();
        let roles = repo.roles(org, after.year).await.map_err(Storage)?;
        for task in &mut tasks {
            task.roll(&after, &roles, months)
        }
        rows.push(Row {
            before,
            after,
            old,
            tasks,
            roles: serde_json::to_string(&roles).map_err(Serialization)?,
        });
    }
    Ok(rows)
}

pub enum Destination {
    Year(i32),
    Event(String),
}

/// Run within a single transaction so a stale row also rolls back the nonce and earlier writes.
pub async fn confirm<R: ScheduleRepository>(
    repo: &R,
    plan: &Preview,
    org: i64,
    uid: u64,
    nonce: &str,
    role: &str,
) -> Result<Destination, TransferError<R::Error>> {
    if org != plan.org || uid != plan.uid || plan.nonce != nonce || plan.rows.is_empty() {
        return Err(Conflict);
    }
    if !repo.claim(org, uid, nonce).await.map_err(Storage)? {
        return Err(Conflict);
    }
    let mut destination = None;
    for row in &plan.rows {
        let id = &row.before.id;
        let now = repo.event(org, id).await.map_err(Storage)?.ok_or(Missing)?;
        let current = repo.tasks(org, id).await.map_err(Storage)?;
        let event = &row.after;
        if now != row.before || current != row.old || event.org != org {
            return Err(Conflict);
        }
        if plan.copy {
            if role != "admin" {
                return Err(Forbidden);
            }
            let roles = repo.roles(org, event.year).await.map_err(Storage)?;
            if row.roles != serde_json::to_string(&roles).map_err(Serialization)? {
                return Err(Conflict);
            }
            repo.copy(event, &row.tasks, uid).await.map_err(Storage)?;
            destination = Some(Destination::Year(event.year));
        } else {
            if event.id != *id || !now.can_edit(org, uid, role) {
                return Err(Forbidden);
            }
            if let Some(owner) = event.owner
                && !repo.assignable(org, owner).await.map_err(Storage)?
            {
                return Err(Forbidden);
            }
            repo.reschedule(event, &row.tasks).await.map_err(Storage)?;
            destination = Some(Destination::Event(id.clone()));
        }
    }
    destination.ok_or(Invalid)
}
