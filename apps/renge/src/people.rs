use crate::{
    events::find,
    models::User,
    tenant::{Policy, Scope},
};
use domains_event::participant::{ParticipantAttendance, ParticipantName};
use laravel::{db, prelude::*};
use libs_shared_primitive::email::Email;
use serde::Serialize;
#[derive(db::FromRow, Serialize)]
pub struct Person {
    id: String,
    name: String,
    email: String,
    attendance: String,
    paid: i64,
    reminded: i64,
}
pub async fn list(org: i64, id: &str) -> laravel::Result<Vec<Person>> {
    db::query!("SELECT p.*,EXISTS(SELECT 1 FROM reminders r WHERE r.org=p.org AND r.event=p.event AND r.person=p.id AND r.day=date('now','+9 hours')) reminded FROM participants p WHERE org={org} AND event={id} ORDER BY created_at,id")
        .select_as()
        .await
}
#[laravel::input]
struct Change {
    name: Option<String>,
    email: Option<String>,
    person: Option<String>,
    attendance: Option<String>,
    action: String,
    paid: Option<i64>,
}
pub async fn update(
    user: Authenticated<User>,
    Params(id): Params<String>,
    req: Request,
) -> laravel::Result<Response> {
    db::transaction(async |_| {
        let s = Scope::write(&user, &req).await?;
        let org = s.org;
        let e = find(org, &id).await?;
        user.authorize(Policy::edit, (&s, &e)).await?;
        let f = req.parse::<Change>()?;
        match f.action.as_str() {
            "remind"=>crate::registration::remind(org,&e).await?,
            "payment"=>{
                let key=f.person.or_abort(400)?;
                let paid=f.paid.filter(|n|matches!(n,0|1)).or_abort(400)?;
                if db::query!("UPDATE participants SET paid={paid} WHERE org={org} AND event={id} AND id={key}").update().await?==0{return Err(laravel::abort(404))}
            }
            "add" => {
                let name = f.name.or_abort(400)?;
                let email = f.email.or_abort(400)?;
                if ParticipantName::try_new(name.clone()).is_err()
                    || Email::try_new(email.clone()).is_err()
                {
                    return Err(laravel::abort(400));
                }
                let exists = db::query!("SELECT EXISTS(SELECT 1 FROM applications a JOIN users u ON u.id=a.uid WHERE a.org={org} AND a.event={id} AND u.email=lower({email}))").scalar::<i64>().await?;
                if exists == Some(1) {
                    return Err(laravel::abort(409));
                }
                let key = uuid::Uuid::new_v4().to_string();
                db::query!("INSERT INTO participants(org,event,id,name,email) VALUES({org},{id},{key},{name},{email})").insert().await?;
                db::query!("INSERT INTO applications SELECT m.org,{id},m.uid,{key} FROM memberships m JOIN users u ON u.id=m.uid WHERE m.org={org} AND m.active AND u.email=lower({email})").insert().await?;
            }
            "delete" | "attendance" => {
                let key = f.person.or_abort(400)?;
                let n = if f.action == "delete" {
                    db::query!("DELETE FROM participants WHERE org={org} AND event={id} AND id={key}")
                        .delete()
                        .await?
                } else {
                    let state = ParticipantAttendance::parse(&f.attendance.or_abort(400)?)
                        .or_abort(400)?
                        .value();
                    db::query!("UPDATE participants SET attendance={state} WHERE org={org} AND event={id} AND id={key}").update().await?
                };
                if n == 0 {
                    return Err(laravel::abort(404));
                }
            }
            _ => return Err(laravel::abort(400)),
        }
        if req.header("hx-request") == Some("true") {
            let people = list(org, &id).await?;
            let registration = crate::registration::info(&s, &e).await?;
            return Ok(view("people", data! {s=>s,e=>e,people=>people,registration=>registration}).into_response());
        }
        Ok(Redirect::to(format!("/events/{id}")).into_response())
    }).await
}
