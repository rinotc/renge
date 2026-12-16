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
}
pub async fn list(org: i64, id: &str) -> laravel::Result<Vec<Person>> {
    db::query!("SELECT * FROM participants WHERE org={org} AND event={id} ORDER BY created_at,id")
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
            "add" => {
                let name = f.name.or_abort(400)?;
                let email = f.email.or_abort(400)?;
                if ParticipantName::try_new(name.clone()).is_err()
                    || Email::try_new(email.clone()).is_err()
                {
                    return Err(laravel::abort(400));
                }
                let key = uuid::Uuid::new_v4().to_string();
                db::query!("INSERT INTO participants(org,event,id,name,email) VALUES({org},{id},{key},{name},{email})").insert().await?;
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
            return Ok(view("people", data! {s=>s,e=>e,people=>people}).into_response());
        }
        Ok(Redirect::to(format!("/events/{id}")).into_response())
    }).await
}
