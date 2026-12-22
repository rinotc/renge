use crate::{
    handlers::{tasks, transfer},
    models::User,
    tenant::{Policy, Scope},
};
use domains_event::schedule::EventDraft;
use laravel::{db, prelude::*, view::View};

use uuid::Uuid;

pub use domains_event::schedule::Event;
pub async fn find(org: i64, id: &str) -> laravel::Result<Event> {
    adapters_sqlite::events::find(org, id).await?.or_abort(404)
}
#[laravel::query]
pub struct Display {
    list: Option<String>,
    q: Option<String>,
    status: Option<String>,
}

pub async fn show(
    user: Authenticated<User>,
    Params(id): Params<String>,
    Query(filter): Query<Display>,
    req: Request,
) -> laravel::Result<View> {
    let s = crate::tenant::Membership::current(&user, req.session()?).await?;
    let e = find(s.org, &id).await?;
    let edit = user.can(Policy::edit, (&s, &e)).await?;
    let tab = req.path().split('/').nth(3).unwrap_or("");
    let mut data = data! {
        s=>s,e=>e,tab=>tab,edit=>edit,year=>e.year,time=>crate::presenters::events::start_time(&e),
        list=>filter.list,q=>filter.q,status=>filter.status
    };
    match tab {
        "" => {
            data.insert("registration", super::registration::info(&s, &e).await?);
            data.insert(
                "previous",
                adapters_sqlite::handover::previous(s.org, &e).await?,
            );
            data.insert("members", tasks::members(s.org).await?);
            data.insert(
                "progress",
                adapters_sqlite::tasks::progress_counts(s.org, &id).await?,
            );
            if edit {
                data.insert(
                    "summary",
                    adapters_sqlite::people::summary(s.org, &id).await?,
                );
            }
        }
        "tasks" => {
            let tasks = tasks::list(s.org, &id).await?;
            data.insert("checklist", crate::presenters::events::checklist(&tasks));
            data.insert("tasks", tasks);
            data.insert("members", tasks::members(s.org).await?);
            data.insert("roles", tasks::roles(s.org, e.year).await?);
        }
        "participants" | "payments" => {
            user.authorize(Policy::edit, (&s, &e)).await?;
            data.insert("people", adapters_sqlite::people::list(s.org, &id).await?);
            if tab == "participants" {
                data.insert("registration", super::registration::info(&s, &e).await?);
            }
        }
        "settings" => {
            user.authorize(Policy::edit, (&s, &e)).await?;
            data.insert("members", tasks::members(s.org).await?);
            data.insert("nonce", Uuid::new_v4().to_string());
        }
        "reviews" => {
            user.authorize(Policy::create, &s).await?;
            data.insert(
                "records",
                adapters_sqlite::handover::load(s.org, &s.role, &e).await?,
            );
        }
        _ => return Err(laravel::abort(404)),
    }
    Ok(view("detail", data))
}
#[laravel::input]
struct Form {
    title: String,
    description: Option<String>,
    location: Option<String>,
    starts_at: Option<String>,
    day: Option<String>,
    time: Option<String>,
    year: Option<i32>,
    owner: Option<u64>,
    status: Option<String>,
    month: Option<i32>,
    end_day: Option<String>,
    external: Option<String>,
    internal: Option<String>,
    payment: Option<String>,
    publication: Option<String>,
    kind: Option<String>,
    note: Option<String>,
}
impl Form {
    async fn build(self, s: &Scope, id: String) -> laravel::Result<Event> {
        let draft = EventDraft {
            title: self.title,
            description: self.description,
            location: self.location,
            starts_at: self.starts_at,
            day: self.day,
            time: self.time,
            year: self.year,
            owner: self.owner,
            status: self.status,
            month: self.month,
            end_day: self.end_day,
            external: self.external,
            internal: self.internal,
            payment: self.payment,
            publication: self.publication,
            kind: self.kind,
            note: self.note,
        };
        let event = draft
            .build(s.org, s.uid, id)
            .map_err(|_| laravel::abort(400))?;
        tasks::validate(s.org, &[event.owner]).await?;
        Ok(event)
    }
}
pub async fn store(user: Authenticated<User>, req: Request) -> laravel::Result<Response> {
    db::transaction(async |_| {
        let s = crate::tenant::Membership::write(&user, &req).await?;
        user.authorize(Policy::create, &s).await?;
        let e = req
            .parse::<Form>()?
            .build(&s, Uuid::new_v4().to_string())
            .await?;
        adapters_sqlite::events::save(&e, true).await?;
        if req.header("hx-request") == Some("true") {
            return Ok(view("card", data! {e=>e,s=>s}).into_response());
        }
        Ok(Redirect::to(format!("/events/{}", e.id)).into_response())
    })
    .await
}
pub async fn edit(
    user: Authenticated<User>,
    Params(id): Params<String>,
    req: Request,
) -> laravel::Result<View> {
    let s = crate::tenant::Membership::write(&user, &req).await?;
    let old = find(s.org, &id).await?;
    user.authorize(Policy::edit, (&s, &old)).await?;
    let e = req.parse::<Form>()?.build(&s, id).await?;
    transfer::change(s, e, &req).await
}
pub async fn destroy(
    user: Authenticated<User>,
    Params(id): Params<String>,
    req: Request,
) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let s = crate::tenant::Membership::write(&user, &req).await?;
        let org = s.org;
        user.authorize(Policy::edit, (&s, &find(org, &id).await?))
            .await?;
        adapters_sqlite::events::delete(org, &id).await?;
        Ok(Redirect::to("/events"))
    })
    .await
}
