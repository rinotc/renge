use crate::{
    calendar::*,
    models::User,
    tasks,
    tenant::{Policy, Scope},
    transfer,
};
use chrono::{NaiveDate, NaiveDateTime, TimeZone};
use domains_event::event::{event_description::EventDescription, event_title::EventTitle};
use laravel::{db, prelude::*, view::View};
use libs_clock::clock::SystemClock;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(db::FromRow, Serialize, Deserialize, Clone, Debug)]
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
    pub month: Option<i32>,
    pub end_day: Option<String>,
    pub external: Option<String>,
    pub internal: Option<String>,
    pub payment: Option<String>,
    pub publication: Option<String>,
    pub kind: String,
    pub note: Option<String>,
    pub source: Option<String>,
}
impl Event {
    pub fn base(&self, anchor: &str) -> Option<&str> {
        match anchor {
            "開催日" => &self.day,
            "外部締切" => &self.external,
            "内部締切" => &self.internal,
            "支払期限" => &self.payment,
            "要項公開日" => &self.publication,
            _ => return None,
        }
        .as_deref()
    }
    pub async fn save(&self, new: bool) -> laravel::Result<()> {
        let Self {
            org,
            id,
            title,
            description,
            location,
            day,
            owner,
            status,
            year,
            starts_at,
            month,
            end_day,
            external,
            internal,
            payment,
            publication,
            kind,
            note,
            source,
        } = self;
        if new {
            db::query!("INSERT INTO events(org,id,title,description,location,day,owner,status,year,starts_at,month,end_day,external,internal,payment,publication,kind,note,source) VALUES({org},{id},{title},{description},{location},{day},{owner},{status},{year},{starts_at},{month},{end_day},{external},{internal},{payment},{publication},{kind},{note},{source})").insert().await?;
        } else {
            db::query!("UPDATE events SET title={title},description={description},location={location},day={day},owner={owner},status={status},year={year},starts_at={starts_at},month={month},end_day={end_day},external={external},internal={internal},payment={payment},publication={publication},kind={kind},note={note} WHERE org={org} AND id={id}").update().await?;
        }
        Ok(())
    }
}
pub async fn find(org: i64, id: &str) -> laravel::Result<Event> {
    db::query!("SELECT * FROM events WHERE org={org} AND id={id}")
        .select_one_as()
        .await?
        .or_abort(404)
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
    let s = Scope::current(&user, &session).await?;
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
    let events=db::query!("SELECT * FROM events WHERE org={org} AND year={year} AND ({status}='' OR status={status}) AND (instr(title,{q}) OR instr(coalesce(location,''),{q})) ORDER BY coalesce(day,CASE WHEN month IS NOT NULL THEN printf('%04d-%02d',year+(month<4),month) ELSE '9999' END),title").select_as::<Event>().await?;
    let tasks=db::query!("SELECT t.* FROM tasks t JOIN events e ON t.org=e.org AND e.id=t.event WHERE e.org={org} AND e.year={year} AND e.kind!='雛形' AND e.status!='中止' AND ({status}='' OR e.status={status}) AND (instr(e.title,{q}) OR instr(coalesce(e.location,''),{q})) ORDER BY due IS NULL,due,t.id").select_as::<tasks::Task>().await?;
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
    let s = Scope::current(&user, &session).await?;
    let e = find(s.org, &id).await?;
    let edit = user.can(Policy::edit, (&s, &e)).await?;
    let people = if edit {
        crate::people::list(s.org, &id).await?
    } else {
        vec![]
    };
    let tasks = tasks::list(s.org, &id).await?;
    let members = tasks::members(s.org).await?;
    let roles = tasks::roles(s.org, e.year).await?;
    let year = e.year;
    let registration = crate::registration::info(&s, &e).await?;
    let records = crate::handover::load(&s, &e).await?;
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
pub fn date(value: &str) -> laravel::Result<NaiveDate> {
    value
        .parse::<NaiveDate>()
        .ok()
        .filter(|d| d.to_string() == value)
        .or_abort(400)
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
        let status = self.status.unwrap_or("確定".into());
        let kind = self.kind.unwrap_or("通常".into());
        let mut day = self.day;
        let mut time = self.time;
        if let Some(dt) = self.starts_at {
            let t = NaiveDateTime::parse_from_str(&dt, "%Y-%m-%dT%H:%M")
                .map_err(|_| laravel::abort(400))?;
            day = Some(t.date().to_string());
            time = Some(t.format("%H:%M").to_string());
        }
        let start = day.as_deref().map(date).transpose()?;
        let year = start.map(fiscal).or(self.year).or_abort(400)?;
        let starts_at = match (start, time) {
            (Some(d), Some(t)) => {
                let tm = chrono::NaiveTime::parse_from_str(&t, "%H:%M")
                    .map_err(|_| laravel::abort(400))?;
                Some(
                    tokyo()
                        .from_local_datetime(&d.and_time(tm))
                        .unwrap()
                        .to_rfc3339(),
                )
            }
            (None, Some(_)) => return Err(laravel::abort(400)),
            _ => None,
        };
        for d in [
            &self.external,
            &self.internal,
            &self.payment,
            &self.publication,
        ]
        .into_iter()
        .flatten()
        {
            date(d)?;
        }
        let valid = match status.as_str() {
            "確定" | "仮" => start.is_some() && self.month.is_none(),
            "未定" => start.is_none() && self.month.is_none(),
            "月のみ" => start.is_none() && matches!(self.month, Some(1..=12)),
            "中止" => self.month.is_none(),
            _ => false,
        };
        if !valid
            || !(1900..=2200).contains(&year)
            || !matches!(kind.as_str(), "通常" | "単発" | "雛形")
            || self
                .end_day
                .as_deref()
                .map(date)
                .transpose()?
                .is_some_and(|d| start.is_none_or(|a| a > d))
            || EventTitle::try_new(self.title.clone()).is_err()
            || self
                .description
                .as_ref()
                .is_some_and(|d| EventDescription::try_new(d.clone()).is_err())
        {
            return Err(laravel::abort(400));
        }
        let owner = Some(self.owner.unwrap_or(s.uid));
        tasks::validate(s.org, &[owner]).await?;
        Ok(Event {
            org: s.org,
            id,
            title: self.title,
            description: self.description,
            location: self.location,
            starts_at,
            day,
            year,
            owner,
            month: self.month,
            end_day: self.end_day,
            external: self.external,
            internal: self.internal,
            payment: self.payment,
            publication: self.publication,
            status,
            kind,
            note: self.note,
            source: None,
        })
    }
}
pub async fn store(user: Authenticated<User>, req: Request) -> laravel::Result<Response> {
    db::transaction(async |_| {
        let s = Scope::write(&user, &req).await?;
        user.authorize(Policy::create, &s).await?;
        let e = req
            .parse::<Form>()?
            .build(&s, Uuid::new_v4().to_string())
            .await?;
        e.save(true).await?;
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
    let s = Scope::write(&user, &req).await?;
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
