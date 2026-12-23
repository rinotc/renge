use crate::{
    calendar::{fiscal, today},
    models::User,
    presenters::events::reminders,
    tenant::{Membership, Policy},
};
use adapters_sqlite::{events, registration, system, tasks};
use domains_event::fields;
use laravel::{prelude::*, view::View};
use libs_clock::clock::SystemClock;
use uuid::Uuid;

#[laravel::query]
pub struct Filter {
    year: Option<i32>,
    q: Option<String>,
    status: Option<String>,
    org: Option<i64>,
}

pub async fn index(
    user: Authenticated<User>,
    Query(f): Query<Filter>,
    req: Request,
) -> laravel::Result<View> {
    let s = Membership::current(&user, req.session()?).await?;
    let org = s.org;
    if f.org.is_some_and(|id| id != org) {
        return Err(laravel::abort(403));
    }
    let now = today(&SystemClock::new());
    let year = f.year.unwrap_or(fiscal(now));
    if !(1900..=2200).contains(&year) {
        return Err(laravel::abort(400));
    }
    let path = req.path();
    let mut data = data! {s=>s,path=>path,year=>year,today=>now.to_string()};
    if matches!(path, "/planning/create" | "/organization/templates") {
        if path == "/organization/templates" {
            user.authorize(Policy::admin, &s).await?;
        } else {
            user.authorize(Policy::create, &s).await?;
        }
        data.insert("catalog", serde_json::to_string(&fields::catalog())?);
        data.insert("defaults", serde_json::to_string(&fields::defaults())?);
        data.insert(
            "templates",
            serde_json::to_string(&events::templates(org).await?)?,
        );
    }
    let page = match path {
        "/" => {
            let events = events::search(org, year, "", "").await?;
            let tasks = tasks::search(org, year, "", "").await?;
            let answers = registration::answers(org, s.uid, year).await?;
            data.insert("items", reminders(&events, &tasks, &answers, s.uid, now));
            data.insert("events", events);
            data.insert("answers", answers);
            data.insert("home_notices", system::notices().await?);
            "index"
        }
        "/events" => {
            let q = f.q.unwrap_or_default();
            let status = f.status.unwrap_or_default();
            data.insert("events", events::search(org, year, &status, &q).await?);
            if s.role != "viewer" {
                data.insert("tasks", tasks::search(org, year, &status, &q).await?);
            }
            data.insert("answers", registration::answers(org, s.uid, year).await?);
            data.insert("q", q);
            data.insert("status", status);
            "events"
        }
        "/tasks" | "/tasks/all" | "/operations" => {
            if path != "/tasks" {
                user.authorize(Policy::create, &s).await?;
                data.insert("members", tasks::members(org).await?);
            }
            data.insert("events", events::search(org, year, "", "").await?);
            data.insert("tasks", tasks::search(org, year, "", "").await?);
            if path == "/operations" {
                "operations"
            } else {
                "task_list"
            }
        }
        "/planning/create" => {
            data.insert("members", events::members(org).await?);
            "create_event"
        }
        "/organization" => {
            user.authorize(Policy::admin, &s).await?;
            "organization"
        }
        "/organization/roles" => {
            user.authorize(Policy::admin, &s).await?;
            data.insert("members", tasks::members(org).await?);
            data.insert("roles", tasks::roles(org, year).await?);
            "roles"
        }
        "/organization/rollover" | "/organization/templates" => {
            user.authorize(Policy::admin, &s).await?;
            data.insert("events", events::search(org, year, "", "").await?);
            if path == "/organization/templates" {
                "templates"
            } else {
                data.insert("nonce", Uuid::new_v4().to_string());
                "rollover"
            }
        }
        _ => return Err(laravel::abort(404)),
    };
    Ok(view(page, data))
}
