use domains_event::task::{Role, Task};
use laravel::db;
use serde::Serialize;
use uuid::Uuid;
struct TaskRow(Task);
impl db::FromRow for TaskRow {
    fn from_row(row: &db::Row) -> laravel::Result<Self> {
        Ok(Self(Task {
            event: row.try_get("event")?,
            id: row.try_get("id")?,
            title: row.try_get("title")?,
            role: row.try_get("role")?,
            leader: row.try_get("leader")?,
            assistant: row.try_get("assistant")?,
            anchor: row.try_get("anchor")?,
            offset_days: row.try_get("offset_days")?,
            due: row.try_get("due")?,
            state: row.try_get("state")?,
            steps: row.try_get("steps")?,
            checked: row.try_get("checked")?,
            url: row.try_get("url")?,
        }))
    }
}
struct RoleRow(Role);
impl db::FromRow for RoleRow {
    fn from_row(row: &db::Row) -> laravel::Result<Self> {
        Ok(Self(Role {
            role: row.try_get("role")?,
            leader: row.try_get("leader")?,
            assistant: row.try_get("assistant")?,
        }))
    }
}
#[derive(db::FromRow, Serialize)]
pub struct Member {
    pub uid: u64,
    pub name: String,
}
pub async fn members(org: i64) -> laravel::Result<Vec<Member>> {
    db::query!("SELECT uid,name FROM memberships JOIN users ON users.id=uid WHERE org={org} AND active AND role!='viewer' ORDER BY name").select_as().await
}
pub async fn roles(org: i64, year: i32) -> laravel::Result<Vec<Role>> {
    db::query!("SELECT r.role, m.uid leader, n.uid assistant FROM roles r LEFT JOIN memberships m ON m.org=r.org AND m.uid=r.leader AND m.active AND m.role!='viewer' LEFT JOIN memberships n ON n.org=r.org AND n.uid=r.assistant AND n.active AND n.role!='viewer' WHERE r.org={org} AND r.year={year} ORDER BY r.role").select_as::<RoleRow>().await.map(|rows|rows.into_iter().map(|row|row.0).collect())
}
pub async fn list(org: i64, id: &str) -> laravel::Result<Vec<Task>> {
    db::query!("SELECT * FROM tasks WHERE org={org} AND event={id} ORDER BY due IS NULL,due,id")
        .select_as::<TaskRow>()
        .await
        .map(|rows| rows.into_iter().map(|row| row.0).collect())
}
pub async fn record(org: i64, event: &str, id: &str, uid: u64) -> laravel::Result<()> {
    db::query!("INSERT INTO history(org,event,task,actor,leader,assistant,state) SELECT org,event,id,{uid},leader,assistant,state FROM tasks WHERE org={org} AND event={event} AND id={id}").insert().await?;
    Ok(())
}
pub async fn insert(task: &Task, org: i64, uid: u64, event: &str) -> laravel::Result<()> {
    let id = Uuid::new_v4().to_string();
    let Task {
        title,
        role,
        leader,
        assistant,
        anchor,
        offset_days,
        due,
        steps,
        url,
        ..
    } = task;
    db::query!("INSERT INTO tasks(org,event,id,title,role,leader,assistant,anchor,offset_days,due,state,steps,url) VALUES({org},{event},{id},{title},{role},{leader},{assistant},{anchor},{offset_days},{due},'未着手',{steps},{url})").insert().await?;
    record(org, event, &id, uid).await
}

pub async fn search(org: i64, year: i32, status: &str, q: &str) -> laravel::Result<Vec<Task>> {
    let tasks=db::query!("SELECT t.* FROM tasks t JOIN event_details e ON t.org=e.org AND e.id=t.event WHERE e.org={org} AND e.year={year} AND e.kind!='雛形' AND e.status!='中止' AND ({status}='' OR e.status={status}) AND (instr(e.title,{q}) OR instr(coalesce(e.location,''),{q})) ORDER BY due IS NULL,due,t.id").select_as::<TaskRow>().await?;
    Ok(tasks.into_iter().map(|row| row.0).collect())
}
pub async fn unfinished(org: i64, year: i32, role: &str) -> laravel::Result<Vec<Task>> {
    let rows=db::query!("SELECT t.* FROM tasks t JOIN event_details e ON e.org=t.org AND e.id=t.event WHERE t.org={org} AND e.year={year} AND t.role={role} AND t.state!='完了'").select_as::<TaskRow>().await?;
    Ok(rows.into_iter().map(|row| row.0).collect())
}
pub async fn find(org: i64, event: &str, id: &str) -> laravel::Result<Option<Task>> {
    let t = db::query!("SELECT * FROM tasks WHERE org={org} AND event={event} AND id={id}")
        .select_one_as::<TaskRow>()
        .await?;
    Ok(t.map(|row| row.0))
}
pub async fn assign(
    org: i64,
    year: i32,
    role: &str,
    leader: Option<u64>,
    assistant: Option<u64>,
) -> laravel::Result<()> {
    db::query!("INSERT INTO roles VALUES({org},{year},{role},{leader},{assistant}) ON CONFLICT(org,year,role) DO UPDATE SET leader=excluded.leader,assistant=excluded.assistant").insert().await?;
    Ok(())
}
pub async fn handover(
    org: i64,
    event: &str,
    id: &str,
    leader: Option<u64>,
    assistant: Option<u64>,
) -> laravel::Result<()> {
    db::query!("UPDATE tasks SET leader={leader},assistant={assistant} WHERE org={org} AND event={event} AND id={id}").update().await?;
    Ok(())
}
pub async fn progress(
    org: i64,
    event: &str,
    id: &str,
    checked: &str,
    state: &str,
) -> laravel::Result<()> {
    db::query!("UPDATE tasks SET checked={checked},state={state} WHERE org={org} AND event={event} AND id={id}").update().await?;
    Ok(())
}
pub async fn edit(org: i64, id: &str, task: &Task) -> laravel::Result<bool> {
    let Task {
        event,
        steps,
        title,
        role,
        leader,
        assistant,
        anchor,
        offset_days: days,
        due,
        url,
        ..
    } = task;
    Ok(db::query!("UPDATE tasks SET checked=CASE WHEN steps IS {steps} THEN checked ELSE '[]' END,title={title},role={role},leader={leader},assistant={assistant},anchor={anchor},offset_days={days},due={due},steps={steps},url={url} WHERE org={org} AND event={event} AND id={id} AND state!='完了'").update().await?>0)
}

#[derive(Serialize, db::FromRow)]
pub struct ProgressCounts {
    done: i64,
    total: i64,
}
pub async fn progress_counts(org: i64, id: &str) -> laravel::Result<Option<ProgressCounts>> {
    db::query!("SELECT count(*) total,count(*) FILTER(WHERE state='完了') done FROM tasks WHERE org={org} AND event={id}").select_one_as().await
}
