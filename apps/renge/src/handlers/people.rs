use crate::{handlers::events::find, models::User, tenant::Policy};
use adapters_sqlite::people::{self, list};
use domains_event::participant::{ParticipantAttendance, ParticipantName};
use laravel::{db, prelude::*};
use libs_shared_primitive::email::Email;
#[laravel::input]
struct Change {
    name: Option<String>,
    email: Option<String>,
    person: Option<String>,
    attendance: Option<String>,
    action: String,
    paid: Option<i64>,
    list: Option<String>,
}
pub async fn update(
    user: Authenticated<User>,
    Params(id): Params<String>,
    req: Request,
) -> laravel::Result<Response> {
    db::transaction(async |_| {
        let s = crate::tenant::Membership::write(&user, &req).await?;
        let org = s.org;
        let e = find(org, &id).await?;
        user.authorize(Policy::edit, (&s, &e)).await?;
        let f = req.parse::<Change>()?;
        match f.action.as_str() {
            "remind" => super::registration::remind(org, &e).await?,
            "payment" => {
                let key = f.person.or_abort(400)?;
                let paid = f.paid.filter(|n| matches!(n, 0 | 1)).or_abort(400)?;
                if !people::pay(org, &id, &key, paid).await? {
                    return Err(laravel::abort(404));
                }
            }
            "add" => {
                let name = f.name.or_abort(400)?;
                let email = f.email.or_abort(400)?;
                if ParticipantName::try_new(name.clone()).is_err()
                    || Email::try_new(email.clone()).is_err()
                {
                    return Err(laravel::abort(400));
                }
                if !people::add(org, &id, &name, &email).await? {
                    return Err(laravel::abort(409));
                }
            }
            "delete" | "attendance" => {
                let key = f.person.or_abort(400)?;
                let changed = if f.action == "delete" {
                    people::remove(org, &id, &key).await?
                } else {
                    let state = ParticipantAttendance::parse(&f.attendance.or_abort(400)?)
                        .or_abort(400)?
                        .value();
                    people::answer(org, &id, &key, state).await?
                };
                if !changed {
                    return Err(laravel::abort(404));
                }
            }
            _ => return Err(laravel::abort(400)),
        }
        let (tab, template, filter) = if f.action == "payment" {
            ("payments", "payments", "all")
        } else {
            ("participants", "people", "pending")
        };
        let filtered = f.list.as_deref() == Some(filter);
        if req.header("hx-request") == Some("true") {
            let people = list(org, &id).await?;
            let registration = super::registration::info(&s, &e).await?;
            return Ok(view(
                template,
                data! {s=>s,e=>e,people=>people,registration=>registration,list=>f.list},
            )
            .into_response());
        }
        let suffix = if filtered {
            format!("?list={filter}")
        } else {
            String::new()
        };
        Ok(Redirect::to(format!("/events/{id}/{tab}{suffix}")).into_response())
    })
    .await
}
