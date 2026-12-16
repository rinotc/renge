use crate::{
    events::{self, Event},
    models::User,
    tasks::Task,
    tenant::{Policy, Scope},
};
use laravel::{db, prelude::*};
use serde::Serialize;
use uuid::Uuid;

#[derive(Serialize, db::FromRow)]
struct Entry {
    title: String,
    at: String,
    state: String,
    actor: String,
    leader: Option<String>,
    assistant: Option<String>,
}
#[derive(Serialize, db::FromRow)]
struct Review {
    id: String,
    body: String,
    decision: String,
}
#[derive(Serialize, db::FromRow)]
struct Template {
    id: String,
    title: String,
    year: i32,
}
#[derive(Serialize)]
pub struct Records {
    history: Vec<Entry>,
    reviews: Vec<Review>,
    templates: Vec<Template>,
    previous: Option<Template>,
}
pub async fn load(s: &Scope, e: &Event) -> laravel::Result<Records> {
    let org = s.org;
    let id = &e.id;
    let parent = &e.source;
    let previous = db::query!("SELECT id,title,year FROM events WHERE org={org} AND id={parent}")
        .select_one_as()
        .await?;
    let history = if s.role == "viewer" {
        vec![]
    } else {
        db::query!("SELECT t.title,datetime(h.at,'+9 hours') AS at,h.state,a.name actor,l.name leader,b.name assistant FROM history h JOIN tasks t ON t.org=h.org AND t.event=h.event AND t.id=h.task JOIN users a ON a.id=h.actor LEFT JOIN users l ON l.id=h.leader LEFT JOIN users b ON b.id=h.assistant WHERE h.org={org} AND h.event={id} ORDER BY h.rowid DESC").select_as().await?
    };
    let reviews = db::query!("SELECT id,body,decision FROM reviews WHERE org={org} AND event={id}")
        .select_as()
        .await?;
    let templates = if s.role == "admin" {
        db::query!("SELECT id,title,year FROM events WHERE org={org} AND kind='雛形' ORDER BY year DESC,title").select_as().await?
    } else {
        vec![]
    };
    Ok(Records {
        history,
        reviews,
        templates,
        previous,
    })
}
#[laravel::input]
struct Feedback {
    body: Option<String>,
    review: Option<String>,
    decision: Option<String>,
    template: Option<String>,
}
pub async fn save(
    user: Authenticated<User>,
    Params(event): Params<String>,
    req: Request,
) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let s = Scope::write(&user, &req).await?;
        user.authorize(Policy::create, &s).await?;
        let org = s.org;
        let uid = s.uid;
        events::find(org, &event).await?;
        let f = req.parse::<Feedback>()?;
        if let Some(id) = f.review {
            user.authorize(Policy::admin, &s).await?;
            let decision = f
                .decision
                .filter(|d| matches!(d.as_str(), "採用" | "見送り"))
                .or_abort(400)?;
            let body=db::query!("UPDATE reviews SET decision={decision} WHERE org={org} AND event={event} AND id={id} AND decision='審査待ち' RETURNING body").scalar::<String>().await?.or_abort(409)?;
            if decision == "採用" {
                let target = f.template.or_abort(400)?;
                let template = events::find(org, &target).await?;
                if template.kind != "雛形" {
                    return Err(laravel::abort(400));
                }
                Task {
                    event: target.clone(),
                    id: String::new(),
                    title: "振り返りの確認".into(),
                    role: None,
                    leader: None,
                    assistant: None,
                    anchor: "開催日".into(),
                    offset_days: -30,
                    due: crate::calendar::deadline(template.day.as_deref(), -30),
                    state: "未着手".into(),
                    steps: Some(body),
                    url: None,
                    checked: "[]".into(),
                }
                .insert(&s, &target)
                .await?;
            }
        } else {
            let body = f.body.filter(|b| b.chars().count() <= 2000).or_abort(400)?;
            let id = Uuid::new_v4().to_string();
            db::query!(
                "INSERT INTO reviews(org,event,id,body,actor) VALUES({org},{event},{id},{body},{uid})"
            )
            .insert()
            .await?;
        }
        Ok(Redirect::to(format!("/events/{event}")))
    }).await
}
