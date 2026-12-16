use crate::{
    models::User,
    tenant::{Policy, Scope},
};
use chrono::{Datelike, FixedOffset, NaiveDateTime, TimeZone};
use domains_event::event::{event_description::EventDescription, event_title::EventTitle};
use laravel::{db, prelude::*, view::View};
use serde::Serialize;
use uuid::Uuid;

#[derive(db::FromRow, Serialize)]
pub struct Event {
    pub org: i64,
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub day: Option<String>,
    pub owner: Option<u64>,
    pub status: String,
    pub year: i32,
    pub starts_at: Option<String>,
}
pub async fn find(org: i64, id: &str) -> laravel::Result<Event> {
    db::query!("SELECT * FROM events WHERE org={org} AND id={id}")
        .select_one_as()
        .await?
        .or_abort(404)
}
pub async fn index(user: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let s = Scope::current(&user, &session).await?;
    let org = s.org;
    let events = db::query!("SELECT * FROM events WHERE org={org} ORDER BY day,id")
        .select_as::<Event>()
        .await?;
    Ok(view("index", data! {s=>s,events=>events}))
}
pub async fn show(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<String>,
) -> laravel::Result<View> {
    let s = Scope::current(&user, &session).await?;
    let e = find(s.org, &id).await?;
    let edit = user.can(Policy::edit, (&s, &e)).await?;
    let people = if edit {
        crate::people::list(s.org, &id).await?
    } else {
        vec![]
    };
    Ok(view("detail", data! {s=>s,e=>e,edit=>edit,people=>people}))
}
#[laravel::input]
struct NewEvent {
    title: String,
    description: Option<String>,
    location: Option<String>,
    starts_at: String,
}
pub async fn store(user: Authenticated<User>, req: Request) -> laravel::Result<Response> {
    let f = req.parse::<NewEvent>()?;
    let title = f.title;
    let description = f.description;
    let location = f.location;
    if EventTitle::try_new(title.clone()).is_err()
        || description
            .as_ref()
            .is_some_and(|d| EventDescription::try_new(d.clone()).is_err())
    {
        return Err(laravel::abort(400));
    }
    let t = NaiveDateTime::parse_from_str(&f.starts_at, "%Y-%m-%dT%H:%M")
        .map_err(|_| laravel::abort(400))?;
    let year = t.year() - i32::from(t.month() < 4);
    let day = t.date().to_string();
    let starts = FixedOffset::east_opt(32400)
        .unwrap()
        .from_local_datetime(&t)
        .unwrap()
        .to_rfc3339();
    let id = Uuid::new_v4().to_string();
    db::transaction(async |_|{
 let s=Scope::write(&user,&req).await?;
 user.authorize(Policy::create,&s).await?;
 let org=s.org;
 let uid=s.uid;
 db::query!("INSERT INTO events(org,id,title,description,location,day,starts_at,year,status,owner) VALUES({org},{id},{title},{description},{location},{day},{starts},{year},'確定',{uid})").insert().await?;
 if req.header("hx-request")==Some("true"){
 let e=find(org,&id).await?;
 return Ok(view("card",data!{e=>e}).into_response())}
 Ok(Redirect::to(format!("/events/{id}")).into_response())
 }).await
}
pub async fn destroy(
    user: Authenticated<User>,
    Params(id): Params<String>,
    req: Request,
) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let s = Scope::write(&user, &req).await?;
        let org = s.org;
        user.authorize(Policy::edit, (&s, &find(org, &id).await?))
            .await?;
        db::query!("DELETE FROM events WHERE org={org} AND id={id}")
            .delete()
            .await?;
        Ok(Redirect::to("/"))
    })
    .await
}
