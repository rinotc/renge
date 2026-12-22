use crate::{calendar::*, handlers::events::find, models::User, tenant::Policy};
use adapters_sqlite::tasks::record;
pub use adapters_sqlite::tasks::{list, members, roles};
pub use domains_event::task::Task;
use laravel::{db, prelude::*};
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
        let s = crate::tenant::Membership::write(&user, &req).await?;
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
        adapters_sqlite::tasks::assign(org, year, &role, leader, assistant).await?;
        if handover.is_some() {
            let rows = adapters_sqlite::tasks::unfinished(org, year, &role).await?;
            for t in rows {
                let event = t.event;
                let id = t.id;
                adapters_sqlite::tasks::handover(org, &event, &id, leader, assistant).await?;
                record(org, &event, &id, s.uid).await?;
            }
        }
        Ok(Redirect::to(format!("/organization/roles?year={year}")))
    })
    .await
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
        let s = crate::tenant::Membership::write(&user, &req).await?;
        let org = s.org;
        let e = find(org, &event).await?;
        let f = req.parse::<Input>()?;
        let anchor = f
            .task
            .as_deref()
            .map(|id| format!("#t{id}"))
            .unwrap_or_default();
        if let Some(state) = f.state {
            let id = f.task.or_abort(400)?;
            let t = adapters_sqlite::tasks::find(org, &event, &id)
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
            let checks = f.checks.unwrap_or_default();
            let n = t.steps.as_deref().unwrap_or_default().lines().count();
            if checks.iter().any(|i| *i >= n) {
                return Err(laravel::abort(400));
            }
            let checked = serde_json::to_string(&checks)?;
            adapters_sqlite::tasks::progress(org, &event, &id, &checked, &state).await?;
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
                Some(
                    domains_event::schedule::date(&f.fixed.or_abort(400)?)
                        .map_err(|_| laravel::abort(400))?
                        .to_string(),
                )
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
            let task = Task {
                checked: "[]".into(),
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
            };

            if let Some(id) = f.task {
                if !adapters_sqlite::tasks::edit(org, &id, &task).await? {
                    return Err(laravel::abort(404));
                }
                record(org, &event, &id, s.uid).await?;
            } else {
                adapters_sqlite::tasks::insert(&task, org, s.uid, &event).await?;
            }
        }
        Ok(Redirect::to(format!("/events/{event}/tasks{anchor}")))
    })
    .await
}
