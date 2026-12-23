use laravel::db;
use serde::Serialize;
#[derive(db::FromRow, Serialize)]
pub struct Shared {
    id: String,
    owned: i64,
    label: String,
    mode: String,
    accepted: i64,
    headcount: Option<i64>,
    used: i64,
    day: Option<String>,
    status: Option<String>,
    month: Option<i32>,
    end_day: Option<String>,
}
#[derive(db::FromRow, Serialize)]
pub struct Step {
    share: String,
    title: String,
    anchor: String,
    days: i32,
}
pub async fn invitation(org: i64) -> laravel::Result<Option<String>> {
    db::query!("SELECT code FROM invitations WHERE org={org} AND expires>CURRENT_TIMESTAMP")
        .scalar()
        .await
}
pub async fn shares(org: i64, admin: bool) -> laravel::Result<Vec<Shared>> {
    db::query!("SELECT h.id,h.host={org} AS owned,h.label,h.mode,h.accepted,h.headcount,h.used,CASE WHEN h.mode='合同' AND h.accepted THEN e.status END status,CASE WHEN h.mode='合同' AND h.accepted THEN e.day END day,CASE WHEN h.mode='合同' AND h.accepted THEN e.month END month,CASE WHEN h.mode='合同' AND h.accepted THEN e.end_day END end_day FROM shares h JOIN event_details e ON e.org=h.host AND e.id=h.event WHERE (h.host={org} OR h.guest={org}) AND (h.accepted OR {admin})").select_as().await
}
pub async fn steps(org: i64) -> laravel::Result<Vec<Step>> {
    db::query!("SELECT p.* FROM shared_steps p JOIN shares h ON h.id=p.share WHERE (h.host={org} OR h.guest={org}) AND h.accepted").select_as().await
}
pub async fn invite(org: i64, code: &str) -> laravel::Result<()> {
    db::query!("INSERT INTO invitations VALUES({org},{code},datetime('now','+1 day')) ON CONFLICT(org) DO UPDATE SET code=excluded.code,expires=excluded.expires").insert().await?;
    Ok(())
}
pub async fn cancel(org: i64) -> laravel::Result<()> {
    db::query!("DELETE FROM invitations WHERE org={org}")
        .delete()
        .await?;
    Ok(())
}
pub async fn claim(org: i64, code: &str) -> laravel::Result<Option<i64>> {
    db::query!("DELETE FROM invitations WHERE code={code} AND org!={org} AND expires>CURRENT_TIMESTAMP RETURNING org").scalar().await
}
pub async fn offer(
    org: i64,
    key: &str,
    event: &str,
    guest: i64,
    label: &str,
    mode: &str,
) -> laravel::Result<bool> {
    Ok(db::query!("INSERT OR IGNORE INTO shares(id,host,event,guest,label,mode) VALUES({key},{org},{event},{guest},{label},{mode})").update().await?>0)
}
pub async fn revoke(org: i64, id: &str) -> laravel::Result<bool> {
    Ok(
        db::query!("DELETE FROM shares WHERE id={id} AND (host={org} OR guest={org})")
            .delete()
            .await?
            > 0,
    )
}
pub async fn accept(org: i64, id: &str) -> laravel::Result<bool> {
    Ok(
        db::query!("UPDATE shares SET accepted=1 WHERE id={id} AND guest={org} AND NOT accepted")
            .update()
            .await?
            > 0,
    )
}
pub async fn count(org: i64, id: &str, n: i32) -> laravel::Result<bool> {
    Ok(db::query!(
        "UPDATE shares SET headcount={n} WHERE id={id} AND guest={org} AND mode='合同' AND accepted"
    )
    .update()
    .await?
        > 0)
}
pub async fn claim_template(org: i64, id: &str) -> laravel::Result<Option<String>> {
    db::query!("UPDATE shares SET used=1 WHERE id={id} AND guest={org} AND mode='雛形' AND accepted AND NOT used RETURNING label").scalar().await
}
pub async fn step(key: &str, title: &str, anchor: &str, days: i32) -> laravel::Result<()> {
    db::query!("INSERT INTO shared_steps VALUES({key},{title},{anchor},{days})")
        .insert()
        .await?;
    Ok(())
}
pub async fn import(
    org: i64,
    event: &str,
    title: &str,
    year: i32,
    id: &str,
) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO events(org,id,title,year,kind) VALUES({org},{event},{title},{year},'雛形')"
    )
    .insert()
    .await?;
    db::query!("INSERT INTO tasks(org,event,id,title,anchor,offset_days,state) SELECT {org},{event},lower(hex(randomblob(16))),title,anchor,days,'未着手' FROM shared_steps WHERE share={id}").insert().await?;
    Ok(())
}
