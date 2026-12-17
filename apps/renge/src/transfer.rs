use crate::{
    calendar::*,
    events::{Event, find},
    models::User,
    tasks::{self, Task},
    tenant::{Policy, Scope},
};
use laravel::{db, prelude::*, view::View};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
#[derive(Serialize, Deserialize)]
struct Preview {
    nonce: String,
    copy: bool,
    uid: u64,
    org: i64,
    rows: Vec<Row>,
}
#[derive(Serialize, Deserialize)]
struct Row {
    before: Event,
    old: Vec<Task>,
    after: Event,
    tasks: Vec<Task>,
    roles: String,
}
#[laravel::input]
struct Selection {
    ids: Vec<String>,
    months: u32,
    nonce: String,
}
#[laravel::input]
struct Confirm {
    nonce: String,
}
fn render(req: &Request, s: Scope, copy: bool, rows: Vec<Row>) -> laravel::Result<View> {
    let nonce = req.parse::<Confirm>()?.nonce;
    if Uuid::parse_str(&nonce).is_err() {
        return Err(laravel::abort(400));
    }
    let plan = Preview {
        nonce,
        copy,
        uid: s.uid,
        org: s.org,
        rows,
    };
    req.session()?.put("preview", &plan);
    Ok(view("preview", data! {s=>s,plan=>plan}))
}
pub async fn change(s: Scope, after: Event, req: &Request) -> laravel::Result<View> {
    let before = find(s.org, &after.id).await?;
    let old = tasks::list(s.org, &after.id).await?;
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
    render(
        req,
        s,
        false,
        vec![Row {
            before,
            old,
            after,
            tasks,
            roles: String::new(),
        }],
    )
}
fn roll(e: &Event, months: u32) -> Event {
    let mut n = e.clone();
    n.source = Some(e.id.clone());
    n.id = Uuid::new_v4().to_string();
    n.owner = None;
    n.kind = "通常".into();
    for d in [
        &mut n.day,
        &mut n.end_day,
        &mut n.external,
        &mut n.internal,
        &mut n.payment,
        &mut n.publication,
    ] {
        *d = shift(d.as_deref(), months);
    }
    n.starts_at = None;
    if let Some(day) = &n.day {
        n.year = fiscal(day.parse().unwrap());
        n.status = "仮".into();
    } else if let Some(m) = n.month {
        let index = (m + 8) % 12 + months as i32;
        n.year += index / 12;
        n.month = Some((index + 3) % 12 + 1);
    } else {
        n.year += (months / 12) as i32;
        n.status = "未定".into();
    }
    n
}
pub async fn preview(user: Authenticated<User>, req: Request) -> laravel::Result<View> {
    let s = Scope::write(&user, &req).await?;
    user.authorize(Policy::admin, &s).await?;
    let f = req.parse::<Selection>()?;
    if f.ids.is_empty() || f.ids.len() > 100 || f.months > 120 || Uuid::parse_str(&f.nonce).is_err()
    {
        return Err(laravel::abort(400));
    }
    let mut rows = vec![];
    let mut seen = std::collections::HashSet::new();
    for id in f.ids {
        if !seen.insert(id.clone()) {
            continue;
        }
        let before = find(s.org, &id).await?;
        let after = roll(&before, f.months);
        if after.year > 2200 {
            return Err(laravel::abort(400));
        }
        let old = tasks::list(s.org, &id).await?;
        let mut tasks = old.clone();
        let roles = tasks::roles(s.org, after.year).await?;
        for t in &mut tasks {
            t.roll(&after, &roles, f.months)
        }
        rows.push(Row {
            before,
            after,
            old,
            tasks,
            roles: serde_json::to_string(&roles)?,
        });
    }
    render(&req, s, true, rows)
}
pub async fn confirm(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    let nonce = req.parse::<Confirm>()?.nonce;
    let session = req.session()?;
    let plan: Preview = session.get("preview").or_abort(409)?;
    db::transaction(async |_| {
        let s = Scope::write(&user, &req).await?;
        let org = s.org;
        let uid = s.uid;
        if org != plan.org || uid != plan.uid || plan.nonce != nonce {
            return Err(laravel::abort(409));
        }
        if db::query!("INSERT OR IGNORE INTO runs VALUES({org},{uid},{nonce})")
            .update()
            .await?
            == 0
        {
            return Err(laravel::abort(409));
        }
        let mut dest = String::from("/");
        for row in &plan.rows {
            let id = &row.before.id;
            let now = find(org, id).await?;
            let current = tasks::list(org, id).await?;
            if serde_json::to_value((&now, current))? != serde_json::to_value((&row.before, &row.old))?
            {
                return Err(laravel::abort(409));
            }
            let e = &row.after;
            if plan.copy {
                user.authorize(Policy::admin, &s).await?;
                if row.roles != serde_json::to_string(&tasks::roles(org, e.year).await?)? {
                    return Err(laravel::abort(409));
                }
                e.save(true).await?;
                for task in &row.tasks {
                    task.insert(&s, &e.id).await?;
                }
                dest = format!("/?year={}", e.year);
            } else {
                user.authorize(Policy::edit, (&s, &now)).await?;
                tasks::validate(org, &[e.owner]).await?;
                e.save(false).await?;
                for t in &row.tasks {
                    let key = &t.id;
                    let due = &t.due;
                    db::query!("UPDATE tasks SET due={due} WHERE org={org} AND event={id} AND id={key} AND anchor!='固定' AND state!='完了'").update().await?;
                }
                dest = format!("/events/{id}");
            }
        }
        session.forget("preview");
        Ok(Redirect::to(dest))
    }).await
}
