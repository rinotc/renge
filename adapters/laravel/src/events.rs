use crate::{
    calendar::*,
    models::User,
    tasks,
    tenant::{Policy, Scope},
    transfer,
};
use domains_event::schedule::EventDraft;
use laravel::{db, prelude::*, view::View};
use libs_clock::clock::SystemClock;

use uuid::Uuid;

pub use domains_event::schedule::Event;
pub async fn find(org: i64, id: &str) -> laravel::Result<Event> {
    adapters_sqlite::events::find(org, id).await?.or_abort(404)
}
#[laravel::query]
pub struct Filter {
    year: Option<i32>,
    q: Option<String>,
    status: Option<String>,
    org: Option<i64>,
}
pub async fn index(
    user: Authenticated<User>,
    session: Session,
    Query(f): Query<Filter>,
) -> laravel::Result<View> {
    let s = crate::tenant::Membership::current(&user, &session).await?;
    let org = s.org;
    if f.org.is_some_and(|id| id != org) {
        return Err(laravel::abort(403));
    }
    let now = today(&SystemClock::new());
    let year = f.year.unwrap_or(fiscal(now));
    if !(1900..=2200).contains(&year) {
        return Err(laravel::abort(400));
    }
    let q = f.q.unwrap_or_default();
    let status = f.status.unwrap_or_default();
    let events = adapters_sqlite::events::search(org, year, &status, &q).await?;
    let tasks = adapters_sqlite::tasks::search(org, year, &status, &q).await?;
    let members = tasks::members(org).await?;
    let roles = tasks::roles(org, year).await?;
    let nonce = Uuid::new_v4().to_string();
    Ok(view(
        "index",
        data! {s=>s,events=>events,year=>year,q=>q,status=>status,tasks=>tasks,members=>members,roles=>roles,today=>now.to_string(),nonce=>nonce},
    ))
}
pub async fn show(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<String>,
) -> laravel::Result<View> {
    let s = crate::tenant::Membership::current(&user, &session).await?;
    let e = find(s.org, &id).await?;
    let edit = user.can(Policy::edit, (&s, &e)).await?;
    let people = if edit {
        adapters_sqlite::people::list(s.org, &id).await?
    } else {
        vec![]
    };
    let tasks = tasks::list(s.org, &id).await?;
    let members = tasks::members(s.org).await?;
    let roles = tasks::roles(s.org, e.year).await?;
    let year = e.year;
    let registration = crate::registration::info(&s, &e).await?;
    let records = adapters_sqlite::handover::load(s.org, &s.role, &e).await?;
    let checklist = tasks
        .iter()
        .map(|t| {
            let checked: Vec<usize> = serde_json::from_str(&t.checked).unwrap_or_default();
            let lines = t
                .steps
                .as_deref()
                .unwrap_or_default()
                .lines()
                .enumerate()
                .map(|(i, line)| (i, line, checked.contains(&i)))
                .collect::<Vec<_>>();
            (&t.id, lines)
        })
        .collect::<std::collections::HashMap<_, _>>();
    let time = e
        .starts_at
        .as_deref()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map(|t| t.with_timezone(&tokyo()).format("%H:%M").to_string());
    let nonce = Uuid::new_v4().to_string();
    Ok(view(
        "detail",
        data! {s=>s,e=>e,registration=>registration,records=>records,checklist=>checklist,edit=>edit,people=>people,members=>members,roles=>roles,tasks=>tasks,year=>year,time=>time,nonce=>nonce},
    ))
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
        Ok(Redirect::to("/"))
    })
    .await
}
