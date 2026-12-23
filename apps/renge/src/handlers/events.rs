use crate::{
    handlers::{tasks, transfer},
    models::User,
    tenant::{Policy, Scope},
};
use adapters_sqlite::events as storage;
use domains_event::{
    fields::{self, Field, Template},
    schedule::EventDraft,
};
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
        s=>s,e=>e,tab=>tab,edit=>edit,year=>e.year,
        list=>filter.list,q=>filter.q,status=>filter.status
    };
    match tab {
        "" => {
            data.insert("registration", super::registration::info(&s, &e).await?);
            data.insert(
                "previous",
                adapters_sqlite::handover::previous(s.org, &e).await?,
            );
            data.insert("members", storage::members(s.org).await?);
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
            data.insert("members", storage::members(s.org).await?);
            data.insert("catalog", serde_json::to_string(&fields::catalog())?);
            data.insert("initial", serde_json::to_string(&e.fields)?);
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
    fields: String,
    year: Option<i32>,
    kind: Option<String>,
}

fn parse_fields(json: &str) -> laravel::Result<Vec<Field>> {
    serde_json::from_str(json).map_err(|_| laravel::abort(400))
}

pub async fn validate_members(e: &Event) -> laravel::Result<()> {
    let members = storage::members(e.org).await?;
    if fields::users(&e.fields).any(|uid| {
        !members
            .iter()
            .any(|m| m.uid == uid && (Some(uid) != e.owner || m.role != "viewer"))
    }) {
        return Err(laravel::abort(403));
    }
    Ok(())
}

impl Form {
    async fn build(self, s: &Scope, id: String) -> laravel::Result<Event> {
        let draft = EventDraft {
            title: self.title,
            fields: parse_fields(&self.fields)?,
            kind: self.kind.unwrap_or_else(|| "通常".into()),
            year: self.year.unwrap_or_else(|| {
                crate::calendar::fiscal(crate::calendar::today(
                    &libs_clock::clock::SystemClock::new(),
                ))
            }),
        };
        let event = draft.build(s.org, id).map_err(|_| laravel::abort(400))?;
        validate_members(&event).await?;
        Ok(event)
    }
}

#[laravel::input]
struct TemplateForm {
    id: Option<String>,
    name: Option<String>,
    fields: Option<String>,
    action: String,
    year: i32,
}
pub async fn template(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let s = crate::tenant::Membership::write(&user, &req).await?;
        user.authorize(Policy::admin, &s).await?;
        let f = req.parse::<TemplateForm>()?;
        match f.action.as_str() {
            "delete" => storage::delete_template(s.org, &f.id.or_abort(400)?).await?,
            "save" => {
                let name = f.name.or_abort(400)?.trim().to_owned();
                if name.is_empty() || name.chars().count() > 80 {
                    return Err(laravel::abort(400));
                }
                let fields = parse_fields(&f.fields.or_abort(400)?)?;
                fields::validate(&fields, true).map_err(|_| laravel::abort(400))?;
                let new = f.id.is_none();
                let id = f.id.unwrap_or_else(|| Uuid::new_v4().to_string());
                storage::save_template(s.org, Template { id, name, fields }, new).await?;
            }
            _ => return Err(laravel::abort(400)),
        }
        Ok(Redirect::to(format!(
            "/organization/templates?year={}",
            f.year
        )))
    })
    .await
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
