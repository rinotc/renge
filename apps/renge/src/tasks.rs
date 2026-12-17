use crate::{
    calendar::*,
    events::{Event, find},
    models::User,
    tenant::{Policy, Scope},
};
use laravel::{db, prelude::*};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
#[derive(db::FromRow, Serialize, Deserialize, Clone, Debug)]
pub struct Task {
    pub event: String,
    pub id: String,
    pub title: String,
    pub role: Option<String>,
    pub leader: Option<u64>,
    pub assistant: Option<u64>,
    pub anchor: String,
    pub offset_days: i32,
    pub due: Option<String>,
    pub state: String,
    pub steps: Option<String>,
    pub checked: String,
    pub url: Option<String>,
}
#[derive(db::FromRow, Serialize)]
pub struct Member {
    pub uid: u64,
    pub name: String,
}
pub async fn members(org: i64) -> laravel::Result<Vec<Member>> {
    db::query!("SELECT uid,name FROM memberships JOIN users ON users.id=uid WHERE org={org} AND active AND role!='viewer' ORDER BY name").select_as().await
}
pub async fn validate(org: i64, ids: &[Option<u64>]) -> laravel::Result<()> {
    let members = members(org).await?;
    if ids
        .iter()
        .flatten()
        .any(|id| !members.iter().any(|m| m.uid == *id))
    {
        return Err(laravel::abort(403));
    }
    Ok(())
}
#[derive(db::FromRow, Serialize)]
pub struct Role {
    pub role: String,
    pub leader: Option<u64>,
    pub assistant: Option<u64>,
}
pub async fn roles(org: i64, year: i32) -> laravel::Result<Vec<Role>> {
    db::query!("SELECT r.role, m.uid leader, n.uid assistant FROM roles r LEFT JOIN memberships m ON m.org=r.org AND m.uid=r.leader AND m.active AND m.role!='viewer' LEFT JOIN memberships n ON n.org=r.org AND n.uid=r.assistant AND n.active AND n.role!='viewer' WHERE r.org={org} AND r.year={year} ORDER BY r.role").select_as().await
}
pub async fn list(org: i64, id: &str) -> laravel::Result<Vec<Task>> {
    db::query!("SELECT * FROM tasks WHERE org={org} AND event={id} ORDER BY due IS NULL,due,id")
        .select_as()
        .await
}
pub async fn record(org: i64, event: &str, id: &str, uid: u64) -> laravel::Result<()> {
    db::query!("INSERT INTO history(org,event,task,actor,leader,assistant,state) SELECT org,event,id,{uid},leader,assistant,state FROM tasks WHERE org={org} AND event={event} AND id={id}").insert().await?;
    Ok(())
}
impl Task {
    pub fn roll(&mut self, e: &Event, roles: &[Role], months: u32) {
        let role = roles.iter().find(|r| Some(&r.role) == self.role.as_ref());
        self.leader = role.and_then(|r| r.leader);
        self.assistant = role.and_then(|r| r.assistant);
        self.state = "未着手".into();
        self.due = if self.anchor == "固定" {
            shift(self.due.as_deref(), months)
        } else {
            deadline(e.base(&self.anchor), self.offset_days)
        };
    }
    pub async fn insert(&self, s: &Scope, event: &str) -> laravel::Result<()> {
        let org = s.org;
        let id = Uuid::new_v4().to_string();
        let Self {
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
        } = self;
        db::query!("INSERT INTO tasks(org,event,id,title,role,leader,assistant,anchor,offset_days,due,state,steps,url) VALUES({org},{event},{id},{title},{role},{leader},{assistant},{anchor},{offset_days},{due},'未着手',{steps},{url})").insert().await?;
        record(org, event, &id, s.uid).await
    }
}
#[laravel::input]
struct Assignment {
    role: String,
    leader: Option<u64>,
    assistant: Option<u64>,
    year: i32,
    handover: Option<String>,
}
pub async fn assign(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let s = Scope::write(&user, &req).await?;
        user.authorize(Policy::admin, &s).await?;
        let Assignment {
            role,
            leader,
            assistant,
            year,
            handover,
        } = req.parse::<Assignment>()?;
        let org = s.org;
        validate(org, &[leader, assistant]).await?;
        db::query!("INSERT INTO roles VALUES({org},{year},{role},{leader},{assistant}) ON CONFLICT(org,year,role) DO UPDATE SET leader=excluded.leader,assistant=excluded.assistant").insert().await?;
        if handover.is_some() {
            let rows=db::query!("SELECT t.* FROM tasks t JOIN events e ON e.org=t.org AND e.id=t.event WHERE t.org={org} AND e.year={year} AND t.role={role} AND t.state!='完了'").select_as::<Task>().await?;
            for t in rows {
                let event = t.event;
                let id = t.id;
                db::query!("UPDATE tasks SET leader={leader},assistant={assistant} WHERE org={org} AND event={event} AND id={id}").update().await?;
                record(org, &event, &id, s.uid).await?;
            }
        }
        Ok(Redirect::to(format!("/?year={year}")))
    }).await
}
#[laravel::input]
struct Input {
    task: Option<String>,
    title: Option<String>,
    role: Option<String>,
    leader: Option<u64>,
    assistant: Option<u64>,
    anchor: Option<String>,
    days: Option<i32>,
    fixed: Option<String>,
    steps: Option<String>,
    url: Option<String>,
    state: Option<String>,
    manual: Option<String>,
    checks: Option<Vec<usize>>,
}
pub async fn update(
    user: Authenticated<User>,
    Params(event): Params<String>,
    req: Request,
) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let s = Scope::write(&user, &req).await?;
        let org = s.org;
        let e = find(org, &event).await?;
        let f = req.parse::<Input>()?;
        if let Some(state) = f.state {
            let id = f.task.or_abort(400)?;
            let t = db::query!("SELECT * FROM tasks WHERE org={org} AND event={event} AND id={id}")
                .select_one_as::<Task>()
                .await?
                .or_abort(404)?;
            if !(user.can(Policy::edit, (&s, &e)).await?
                || (s.role == "staff" && [t.leader, t.assistant].contains(&Some(s.uid))))
            {
                return Err(laravel::abort(403));
            }
            if !["未着手", "進行中", "確認待ち", "完了"].contains(&state.as_str()) {
                return Err(laravel::abort(400));
            }
            let checks=f.checks.unwrap_or_default();
            let n=t.steps.as_deref().unwrap_or_default().lines().count();
            if checks.iter().any(|i|*i>=n){return Err(laravel::abort(400))}
            let checked=serde_json::to_string(&checks)?;
            db::query!("UPDATE tasks SET checked={checked},state={state} WHERE org={org} AND event={event} AND id={id}")
                .update()
                .await?;
            record(org, &event, &id, s.uid).await?;
        } else {
            user.authorize(Policy::edit, (&s, &e)).await?;
            let anchor = f.anchor.or_abort(400)?;
            let days = f.days.unwrap_or(0);
            if !(-3650..=3650).contains(&days)
                || ![
                    "開催日",
                    "外部締切",
                    "内部締切",
                    "支払期限",
                    "要項公開日",
                    "固定",
                ]
                .contains(&anchor.as_str())
                || f.url
                    .as_ref()
                    .is_some_and(|url| !url.starts_with("https://"))
            {
                return Err(laravel::abort(400));
            }
            let due = if anchor == "固定" {
                Some(crate::events::date(&f.fixed.or_abort(400)?)?.to_string())
            } else {
                deadline(e.base(&anchor), days)
            };
            let rs = roles(org, e.year).await?;
            let r = rs.iter().find(|r| Some(&r.role) == f.role.as_ref());
            let (leader, assistant) = match r {
                Some(role) if f.manual.is_none() => (role.leader, role.assistant),
                _ => (f.leader, f.assistant),
            };
            validate(org, &[leader, assistant]).await?;
            let title = f.title.or_abort(400)?;
            let role = f.role;
            let steps = f.steps;
            let url = f.url;
            if let Some(id) = f.task {
                let n=db::query!("UPDATE tasks SET checked=CASE WHEN steps IS {steps} THEN checked ELSE '[]' END,title={title},role={role},leader={leader},assistant={assistant},anchor={anchor},offset_days={days},due={due},steps={steps},url={url} WHERE org={org} AND event={event} AND id={id} AND state!='完了'").update().await?;
                if n == 0 {
                    return Err(laravel::abort(404));
                }
                record(org, &event, &id, s.uid).await?;
            } else {
                Task {
                    checked:"[]".into(),
                    id: String::new(),
                    event: event.clone(),
                    title,
                    role,
                    leader,
                    assistant,
                    anchor,
                    offset_days: days,
                    due,
                    state: "未着手".into(),
                    steps,
                    url,
                }
                .insert(&s, &event)
                .await?;
            }
        }
        Ok(Redirect::to(format!("/events/{event}")))
    }).await
}
