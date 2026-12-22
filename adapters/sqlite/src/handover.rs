use domains_event::schedule::Event;
use laravel::db;
use serde::Serialize;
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
pub struct Template {
    id: String,
    title: String,
    year: i32,
}
#[derive(Serialize)]
pub struct Records {
    history: Vec<Entry>,
    reviews: Vec<Review>,
    templates: Vec<Template>,
}
pub async fn previous(org: i64, e: &Event) -> laravel::Result<Option<Template>> {
    let parent = &e.source;
    db::query!("SELECT id,title,year FROM events WHERE org={org} AND id={parent}")
        .select_one_as()
        .await
}
pub async fn load(org: i64, role: &str, e: &Event) -> laravel::Result<Records> {
    let id = &e.id;
    let history = if role == "viewer" {
        vec![]
    } else {
        db::query!("SELECT t.title,datetime(h.at,'+9 hours') AS at,h.state,a.name actor,l.name leader,b.name assistant FROM history h JOIN tasks t ON t.org=h.org AND t.event=h.event AND t.id=h.task JOIN users a ON a.id=h.actor LEFT JOIN users l ON l.id=h.leader LEFT JOIN users b ON b.id=h.assistant WHERE h.org={org} AND h.event={id} ORDER BY h.rowid DESC").select_as().await?
    };
    let reviews = db::query!("SELECT id,body,decision FROM reviews WHERE org={org} AND event={id}")
        .select_as()
        .await?;
    let templates = if role == "admin" {
        db::query!("SELECT id,title,year FROM events WHERE org={org} AND kind='雛形' ORDER BY year DESC,title").select_as().await?
    } else {
        vec![]
    };
    Ok(Records {
        history,
        reviews,
        templates,
    })
}

pub async fn decide(
    org: i64,
    event: &str,
    id: &str,
    decision: &str,
) -> laravel::Result<Option<String>> {
    db::query!("UPDATE reviews SET decision={decision} WHERE org={org} AND event={event} AND id={id} AND decision='審査待ち' RETURNING body").scalar().await
}
pub async fn add(org: i64, event: &str, id: &str, body: &str, uid: u64) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO reviews(org,event,id,body,actor) VALUES({org},{event},{id},{body},{uid})"
    )
    .insert()
    .await?;
    Ok(())
}
