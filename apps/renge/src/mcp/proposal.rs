mod import;
use super::*;
use crate::{tenant::Scope, usecases::transfer};
use adapters_sqlite::{events, tasks, transfer::SqliteSchedule};
use domains_event::{
    fields,
    schedule::{Event, EventDraft, date},
    task::Task,
};

pub(super) fn tools() -> Vec<Value> {
    let mut out = vec![import::tool()];
    for (name, description, keys, required) in [
        (
            "preview_event",
            "行事作成または編集。新規はtitleとdayが必須。dayはYYYY-MM-DD",
            "event title day location note",
            "",
        ),
        (
            "preview_task",
            "準備タスク作成または編集。担当は団体内の表示名で指定。dueは固定日",
            "event task title due leader assistant",
            "event",
        ),
        (
            "preview_progress",
            "タスクの状態を未着手・進行中・確認待ち・完了のいずれかに変更",
            "event task state",
            "event task state",
        ),
        (
            "preview_transfer",
            "指定した行事をmonthsか月後に複製。年度更新は12",
            "events months",
            "events months",
        ),
    ] {
        let mut props = json!({});
        for key in keys.split_whitespace() {
            props[key] = match key {
                "events" => json!({"type":"array","items":{"type":"string"},"maxItems":100}),
                "months" => json!({"type":"integer"}),
                _ => json!({"type":"string"}),
            };
        }
        out.push(json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":props,"required":required.split_whitespace().collect::<Vec<_>>(),"additionalProperties":false},"annotations":{"readOnlyHint":false,"destructiveHint":false}}));
    }
    out
}
#[derive(Serialize, Deserialize)]
enum Plan {
    Batch(Vec<import::Item>),
    New(Box<Event>),
    Schedule(transfer::Preview),
    Work {
        event: Box<Event>,
        before: Option<Box<Task>>,
        after: Box<Task>,
        progress: bool,
    },
}
fn text<'a>(a: &'a Value, key: &str) -> laravel::Result<&'a str> {
    a[key]
        .as_str()
        .filter(|v| !v.trim().is_empty() && v.chars().count() <= 2000)
        .or_abort(400)
}
fn field(draft: &mut EventDraft, key: &str, value: &str) -> laravel::Result<()> {
    let mut f = fields::catalog()
        .into_iter()
        .find(|f| f.key.as_deref() == Some(key))
        .or_abort(400)?;
    f.values = vec![value.into()];
    if let Some(old) = draft.fields.iter_mut().find(|old| old.key == f.key) {
        old.values = f.values
    } else {
        draft.fields.push(f)
    }
    Ok(())
}
async fn prepare(s: &Scope, id: &str, name: &str, a: &Value) -> laravel::Result<Plan> {
    let org = s.org;
    let uid = s.uid;
    if s.role == "viewer" {
        return Err(laravel::abort(403));
    }
    if name == "preview_transfer" {
        if s.role != "admin" {
            return Err(laravel::abort(403));
        }
        let ids: Vec<String> = serde_json::from_value(a["events"].clone())
            .ok()
            .or_abort(400)?;
        let months: u32 = serde_json::from_value(a["months"].clone())
            .ok()
            .or_abort(400)?;
        let rows = transfer::preview(&SqliteSchedule, org, ids, months)
            .await
            .map_err(|_| laravel::abort(400))?;
        return Ok(Plan::Schedule(transfer::Preview {
            org,
            uid,
            nonce: id.into(),
            copy: true,
            rows,
        }));
    }
    let existing = if a.get("event").is_some() {
        Some(events::find(org, text(a, "event")?).await?.or_abort(404)?)
    } else {
        None
    };
    if let Some(e) = &existing
        && name != "preview_progress"
        && !e.can_edit(org, uid, &s.role)
    {
        return Err(laravel::abort(403));
    }
    if name == "preview_event" {
        let mut draft = if let Some(e) = &existing {
            EventDraft {
                year: e.year,
                kind: e.kind.clone(),
                title: e.title.clone(),
                fields: e.fields.clone(),
            }
        } else {
            text(a, "day")?;
            EventDraft {
                year: 0,
                kind: "通常".into(),
                title: text(a, "title")?.into(),
                fields: vec![],
            }
        };
        if a.get("title").is_some() {
            draft.title = text(a, "title")?.into();
        }
        for key in ["day", "location", "note"] {
            if a.get(key).is_some() {
                field(&mut draft, key, text(a, key)?)?;
            }
        }
        let mut after = draft
            .build(
                org,
                existing
                    .as_ref()
                    .map(|e| e.id.clone())
                    .unwrap_or_else(|| id.into()),
            )
            .map_err(|_| laravel::abort(400))?;
        if let Some(before) = existing {
            after.source = before.source.clone();
            let old = tasks::list(org, &before.id).await?;
            return Ok(Plan::Schedule(transfer::Preview {
                org,
                uid,
                nonce: id.into(),
                copy: false,
                rows: vec![transfer::change(before, after, old)],
            }));
        }
        return Ok(Plan::New(Box::new(after)));
    }
    let e = existing.or_abort(400)?;
    let before = if a.get("task").is_some() {
        Some(Box::new(
            tasks::find(org, &e.id, text(a, "task")?)
                .await?
                .or_abort(404)?,
        ))
    } else {
        None
    };
    let mut after = if let Some(t) = &before {
        t.clone()
    } else {
        Box::new(Task {
            event: e.id.clone(),
            id: String::new(),
            title: text(a, "title")?.into(),
            role: None,
            leader: None,
            assistant: None,
            anchor: "開催日".into(),
            offset_days: 0,
            due: e.day.clone(),
            state: "未着手".into(),
            steps: None,
            checked: "[]".into(),
            url: None,
        })
    };
    let progress = name == "preview_progress";
    if progress {
        if before.is_none()
            || !(e.can_edit(org, uid, &s.role)
                || s.role == "staff" && [after.leader, after.assistant].contains(&Some(uid)))
        {
            return Err(laravel::abort(403));
        }
        let state = text(a, "state")?;
        if !matches!(state, "未着手" | "進行中" | "確認待ち" | "完了") {
            return Err(laravel::abort(400));
        }
        after.state = state.into();
    } else {
        if after.state == "完了" {
            return Err(laravel::abort(409));
        }
        if a.get("title").is_some() {
            after.title = text(a, "title")?.into();
        }
        if a.get("due").is_some() {
            after.due = Some(
                date(text(a, "due")?)
                    .map_err(|_| laravel::abort(400))?
                    .to_string(),
            );
            after.anchor = "固定".into();
            after.offset_days = 0;
        }
        let members = tasks::members(org).await?;
        for (key, slot) in [
            ("leader", &mut after.leader),
            ("assistant", &mut after.assistant),
        ] {
            if let Some(who) = a[key].as_str() {
                let mut matches = members.iter().filter(|m| m.name == who);
                *slot = Some(matches.next().or_abort(400)?.uid);
                if matches.next().is_some() {
                    return Err(laravel::abort(409));
                }
            }
        }
    }
    Ok(Plan::Work {
        event: Box::new(e),
        before,
        after,
        progress,
    })
}
impl Plan {
    fn target(&self) -> String {
        match self {
            Self::Batch(items) => items
                .iter()
                .map(|r| r.event.id.as_str())
                .collect::<Vec<_>>()
                .join(","),
            Self::New(e) => e.id.clone(),
            Self::Schedule(p) => p
                .rows
                .iter()
                .map(|r| r.before.id.as_str())
                .collect::<Vec<_>>()
                .join(","),
            Self::Work { event, after, .. } => format!("{}/{}", event.id, after.id),
        }
    }
    fn summary(&self) -> Value {
        match self{
 Self::Batch(items)=>json!(items.iter().map(|r|json!({"title":rpc::clean(&r.event.title),"day":r.event.day,"tasks":r.tasks.len()})).collect::<Vec<_>>()),
 Self::New(e)=>json!({"title":rpc::clean(&e.title),"day":e.day}),
 Self::Schedule(p)=>json!(p.rows.iter().map(|r|json!({"title":rpc::clean(&r.after.title),"before":r.before.day,"after":r.after.day,"tasks":r.tasks.len()})).collect::<Vec<_>>()),
 Self::Work{event,after,..}=>json!({"event":event.id,"title":rpc::clean(&after.title),"state":after.state,"due":after.due})
 }
    }
    async fn apply(&self, s: &Scope, id: &str) -> laravel::Result<()> {
        let org = s.org;
        let uid = s.uid;
        match self {
            Self::Batch(items) => import::apply(s, items).await?,
            Self::New(e) => {
                if s.role == "viewer" || org != e.org {
                    return Err(laravel::abort(403));
                }
                events::save(e, true).await?;
            }
            Self::Schedule(p) => {
                if !p.copy {
                    for row in &p.rows {
                        crate::usecases::members::validate_members(&row.after).await?;
                    }
                }
                transfer::confirm(&SqliteSchedule, p, org, uid, id, &s.role)
                    .await
                    .map_err(|_| laravel::abort(409))?;
            }
            Self::Work {
                event,
                before,
                after,
                progress,
            } => {
                let key = &event.id;
                if events::find(org, key).await?.as_ref() != Some(event) {
                    return Err(laravel::abort(409));
                }
                if let Some(old) = before
                    && tasks::find(org, key, &old.id).await?.as_ref() != Some(old)
                {
                    return Err(laravel::abort(409));
                }
                let edit = event.can_edit(org, uid, &s.role);
                if *progress {
                    if !(edit
                        || s.role == "staff"
                            && [after.leader, after.assistant].contains(&Some(uid)))
                    {
                        return Err(laravel::abort(403));
                    }
                    tasks::progress(org, key, &after.id, &after.checked, &after.state).await?;
                } else {
                    if !edit {
                        return Err(laravel::abort(403));
                    }
                    let members = tasks::members(org).await?;
                    if [after.leader, after.assistant]
                        .into_iter()
                        .flatten()
                        .any(|u| !members.iter().any(|m| m.uid == u))
                    {
                        return Err(laravel::abort(409));
                    }
                    if before.is_none() {
                        return tasks::insert(after, org, uid, key).await;
                    }
                    if !tasks::edit(org, &after.id, after).await? {
                        return Err(laravel::abort(409));
                    }
                }
                tasks::record(org, key, &after.id, uid).await?;
            }
        }
        Ok(())
    }
}
pub(super) async fn create(
    s: &Scope,
    connection: &str,
    name: &str,
    a: &Value,
) -> laravel::Result<Value> {
    let id = Uuid::new_v4().to_string();
    let org = s.org;
    let uid = s.uid;
    let i = issuer()?;
    let plan = if name == "preview_import" {
        match import::batch(s, a).await? {
            Ok(items) => Plan::Batch(items),
            Err(problem) => return Ok(problem),
        }
    } else {
        prepare(s, &id, name, a).await?
    };
    let target = plan.target();
    let body = serde_json::to_string(&plan)?;
    db::transaction(async |_|{
 db::query!("DELETE FROM mcp_proposals WHERE expires<=unixepoch()").delete().await?;
 let expires:i64=db::query!("INSERT INTO mcp_proposals SELECT {id},id,{body},min(expires,unixepoch()+900) FROM mcp_grants WHERE id={connection} AND uid={uid} AND org={org} AND scope='read propose' AND expires>unixepoch() RETURNING expires").scalar().await?.or_abort(403)?;
 db::query!("INSERT INTO mcp_history(id,org,uid,client,operation,target,result) SELECT {id},{org},{uid},client,{name},{target},'提案' FROM mcp_grants WHERE id={connection}").insert().await?;
 Ok(json!({"organization":org,"preview":plan.summary(),"expires":expires,"review_url":format!("{i}/proposals/{id}"),"notice":"未反映。本人が蓮華で差分を確認してください"}))
 }).await
}
#[derive(db::FromRow)]
struct Pending {
    plan: String,
    callback: String,
    expires: i64,
}
async fn load(s: &Scope, id: &str) -> laravel::Result<(Plan, Pending)> {
    let org = s.org;
    let uid = s.uid;
    let i = issuer()?;
    let row:Pending=db::query!("SELECT p.plan,g.callback,p.expires FROM mcp_proposals p JOIN mcp_grants g ON g.id=p.connection JOIN account_access a ON a.uid=g.uid AND a.generation=g.generation WHERE g.uid={uid} AND g.org={org} AND g.issuer={i} AND p.id={id} AND g.scope='read propose' AND g.expires>unixepoch() AND p.expires>unixepoch()").select_one_as().await?.or_abort(409)?;
    if !callback(&row.callback) {
        return Err(laravel::abort(403));
    }
    Ok((serde_json::from_str(&row.plan)?, row))
}
pub(super) async fn show(
    user: Authenticated<User>,
    Params(id): Params<String>,
    session: Session,
) -> laravel::Result<View> {
    let s = Membership::current(&user, &session).await?;
    let (plan, row) = load(&s, &id).await?;
    let nonce = Uuid::new_v4().to_string();
    session.put("mcp_review", (&id, &nonce));
    let expires = chrono::DateTime::from_timestamp(row.expires, 0)
        .or_abort(409)?
        .with_timezone(&chrono::FixedOffset::east_opt(32400).unwrap())
        .format("%H:%M:%S")
        .to_string();
    Ok(view(
        "proposal",
        data! {s=>s,plan=>plan,nonce=>nonce,expires=>expires,client=>row.callback,members=>tasks::members(s.org).await?},
    ))
}
#[laravel::input]
struct Confirm {
    nonce: String,
}
pub(super) async fn confirm(
    user: Authenticated<User>,
    Params(id): Params<String>,
    req: Request,
) -> laravel::Result<Redirect> {
    let session = req.session()?;
    let review: (String, String) = session.get("mcp_review").or_abort(409)?;
    if review != (id.clone(), req.parse::<Confirm>()?.nonce) {
        return Err(laravel::abort(409));
    }
    db::transaction(async |_|{
 let s=Membership::write(&user,&req).await?;
 let (plan,_)=load(&s,&id).await?;
 if db::query!("DELETE FROM mcp_proposals WHERE id={id}").delete().await?!=1{return Err(laravel::abort(409))}
 plan.apply(&s,&id).await?;
 db::query!("INSERT INTO mcp_history(id,org,uid,client,operation,target,result) SELECT id,org,uid,client,operation,target,'承認' FROM mcp_history WHERE id={id} AND result='提案'").insert().await?;
 Ok(())
 }).await?;
    session.forget("mcp_review");
    Ok(Redirect::to("/"))
}
