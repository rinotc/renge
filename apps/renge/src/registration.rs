use crate::{
    calendar::today,
    events::{Event, find},
    models::User,
    tenant::Scope,
};
use laravel::{db, prelude::*};
use libs_clock::clock::SystemClock;
use serde::Serialize;
#[derive(Serialize)]
pub struct Registration {
    open: bool,
    deadline: Option<String>,
    attendance: Option<String>,
}
pub async fn info(s: &Scope, e: &Event) -> laravel::Result<Registration> {
    let org = s.org;
    let uid = s.uid;
    let id = &e.id;
    let attendance=db::query!("SELECT attendance FROM participants p JOIN applications a ON a.org=p.org AND a.event=p.event AND a.person=p.id WHERE a.org={org} AND a.event={id} AND a.uid={uid}").scalar::<String>().await?;
    let (deadline, open) = window(e);
    Ok(Registration {
        open,
        deadline,
        attendance,
    })
}
fn window(e: &Event) -> (Option<String>, bool) {
    let deadline = e.internal.clone().or(e.external.clone()).or(e.day.clone());
    let now = today(&SystemClock::new()).to_string();
    let open = e.status != "中止"
        && e.kind != "雛形"
        && deadline.as_ref().is_none_or(|d| d >= &now)
        && e.day.as_ref().is_none_or(|d| d >= &now);
    (deadline, open)
}
#[laravel::input]
struct Answer {
    attendance: String,
}
pub async fn apply(
    user: Authenticated<User>,
    Params(id): Params<String>,
    req: Request,
) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let s = Scope::write(&user, &req).await?;
        let org = s.org;
        let uid = s.uid;
        let e = find(org, &id).await?;
        if !info(&s, &e).await?.open {
            return Err(laravel::abort(409));
        }
        let attendance = req.parse::<Answer>()?.attendance;
        if !matches!(attendance.as_str(), "attending" | "declined") {
            return Err(laravel::abort(400));
        }
        let person =
            db::query!("SELECT person FROM applications WHERE org={org} AND event={id} AND uid={uid}")
                .scalar::<String>()
                .await?;
        if let Some(key) = person {
            db::query!("UPDATE participants SET attendance={attendance} WHERE org={org} AND event={id} AND id={key}").update().await?;
        } else {
            let key = uuid::Uuid::new_v4().to_string();
            let name = &user.name;
            let email = &user.email;
            db::query!("INSERT INTO participants(org,event,id,name,email,attendance) VALUES({org},{id},{key},{name},{email},{attendance})").insert().await?;
            db::query!("INSERT INTO applications VALUES({org},{id},{uid},{key})")
                .insert()
                .await?;
        }
        Ok(Redirect::to(format!("/events/{id}")))
    }).await
}
/// Record only test deliveries, atomically and once per JST day across processes.
pub async fn remind(org: i64, e: &Event) -> laravel::Result<()> {
    if e.org != org || !window(e).1 {
        return Err(laravel::abort(409));
    }
    let id = &e.id;
    let today = today(&SystemClock::new()).to_string();
    let message = format!("{} の出欠をお知らせください。", e.title);
    db::query!("INSERT INTO reminders(org,event,person,day,recipient,message) SELECT org,event,id,{today},'test-only',{message} FROM participants WHERE org={org} AND event={id} AND attendance='pending' ON CONFLICT(org,event,person,day) DO NOTHING").insert().await?;
    Ok(())
}

/// Dry run for a scheduler, scoped to a named administrator and one organization.
#[laravel::console::command("renge:remind")]
pub async fn daily(org: i64, admin: u64) -> laravel::Result<()> {
    db::transaction(async |_| {
        let user=User::find_or_fail(admin).await?;
        let scope=Scope::load(&user,org).await?;
        user.authorize(crate::tenant::Policy::admin,&scope).await?;
        let today=today(&SystemClock::new()).to_string();
        let rows=db::query!("SELECT * FROM events WHERE org={org} AND kind!='雛形' AND status!='中止' AND (day IS NULL OR day>={today}) AND coalesce(internal,external,day)>={today}").select_as::<Event>().await?;
        for event in rows{remind(org,&event).await?;}
        Ok(())
    }).await
}
