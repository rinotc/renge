use laravel::db;
use serde::Serialize;
#[derive(db::FromRow, Serialize)]
pub struct Person {
    id: String,
    name: String,
    email: String,
    attendance: String,
    paid: i64,
    reminded: i64,
}
pub async fn list(org: i64, id: &str) -> laravel::Result<Vec<Person>> {
    db::query!("SELECT p.*,EXISTS(SELECT 1 FROM reminders r WHERE r.org=p.org AND r.event=p.event AND r.person=p.id AND r.day=date('now','+9 hours')) reminded FROM participants p WHERE org={org} AND event={id} ORDER BY created_at,id")
        .select_as()
        .await
}
pub async fn add(org: i64, id: &str, name: &str, email: &str) -> laravel::Result<bool> {
    let exists = db::query!("SELECT EXISTS(SELECT 1 FROM applications a JOIN users u ON u.id=a.uid WHERE a.org={org} AND a.event={id} AND u.email=lower({email}))").scalar::<i64>().await?;
    if exists == Some(1) {
        return Ok(false);
    }
    let key = uuid::Uuid::new_v4().to_string();
    db::query!(
        "INSERT INTO participants(org,event,id,name,email) VALUES({org},{id},{key},{name},{email})"
    )
    .insert()
    .await?;
    db::query!("INSERT INTO applications SELECT m.org,{id},m.uid,{key} FROM memberships m JOIN users u ON u.id=m.uid WHERE m.org={org} AND m.active AND u.email=lower({email})").insert().await?;

    Ok(true)
}
pub async fn pay(org: i64, id: &str, key: &str, paid: i64) -> laravel::Result<bool> {
    Ok(db::query!(
        "UPDATE participants SET paid={paid} WHERE org={org} AND event={id} AND id={key}"
    )
    .update()
    .await?
        != 0)
}
pub async fn answer(org: i64, id: &str, key: &str, state: &str) -> laravel::Result<bool> {
    Ok(db::query!(
        "UPDATE participants SET attendance={state} WHERE org={org} AND event={id} AND id={key}"
    )
    .update()
    .await?
        != 0)
}
pub async fn remove(org: i64, id: &str, key: &str) -> laravel::Result<bool> {
    Ok(
        db::query!("DELETE FROM participants WHERE org={org} AND event={id} AND id={key}")
            .delete()
            .await?
            != 0,
    )
}

#[derive(db::FromRow, Serialize)]
pub struct Summary {
    attending: i64,
    pending: i64,
    paid: i64,
}
pub async fn summary(org: i64, id: &str) -> laravel::Result<Option<Summary>> {
    db::query!(
        "SELECT count(*) FILTER(WHERE attendance='attending') attending,
        count(*) FILTER(WHERE attendance='pending') pending,
        count(*) FILTER(WHERE attendance='attending' AND paid) paid
        FROM participants WHERE org={org} AND event={id}"
    )
    .select_one_as()
    .await
}
