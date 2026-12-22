use laravel::db;
use serde::Serialize;

#[derive(db::FromRow, Serialize)]
pub struct Organization {
    pub id: i64,
    pub name: String,
    pub paused: i64,
    admins: i64,
    members: i64,
    events: i64,
}
pub async fn organizations(q: &str) -> laravel::Result<Vec<Organization>> {
    db::query!(
        "SELECT o.id,o.name,s.org IS NOT NULL paused,
 (SELECT count(*) FROM memberships WHERE org=o.id AND active AND role='admin' AND uid NOT IN (SELECT uid FROM account_access WHERE suspended)) admins,
 (SELECT count(*) FROM memberships WHERE org=o.id AND active) members,
 (SELECT count(*) FROM events WHERE org=o.id) events
 FROM organizations o LEFT JOIN suspended_orgs s ON s.org=o.id
 WHERE instr(lower(o.name),lower({q})) ORDER BY o.id DESC"
    )
    .select_as()
    .await
}
#[derive(db::FromRow, Serialize)]
pub struct Account {
    id: u64,
    name: String,
    email: String,
    operator: i64,
    suspended: i64,
}
pub async fn users(q: &str) -> laravel::Result<Vec<Account>> {
    db::query!(
        "SELECT id,name,email,s.uid IS NOT NULL operator,a.suspended FROM users JOIN account_access a ON a.uid=id LEFT JOIN system_admins s ON s.uid=id
 WHERE instr(lower(name),lower({q})) OR instr(lower(email),lower({q})) ORDER BY operator DESC,id"
    )
    .select_as()
    .await
}
#[derive(db::FromRow, Serialize)]
pub struct Affiliation {
    org: i64,
    name: String,
    role: String,
    active: i64,
}
pub async fn affiliations(uid: u64) -> laravel::Result<Vec<Affiliation>> {
    db::query!("SELECT org,name,role,active FROM memberships JOIN organizations ON id=org WHERE uid={uid} ORDER BY name").select_as().await
}
#[derive(db::FromRow, Serialize)]
pub struct Entry {
    actor: String,
    action: String,
    target: String,
    stamp: String,
}
pub async fn history() -> laravel::Result<Vec<Entry>> {
    db::query!("SELECT coalesce(u.name||' #'||l.actor,'CLI') actor,action,target,datetime(l.created_at,'+9 hours') stamp
 FROM system_log l LEFT JOIN users u ON u.id=l.actor ORDER BY l.id DESC LIMIT 100").select_as().await
}
pub async fn record(actor: Option<u64>, action: &str, target: &str) -> laravel::Result<()> {
    db::query!("INSERT INTO system_log(actor,action,target) VALUES({actor},{action},{target})")
        .insert()
        .await?;
    Ok(())
}
pub async fn org_name(org: i64) -> laravel::Result<Option<String>> {
    db::query!("SELECT name FROM organizations WHERE id={org}")
        .scalar()
        .await
}
pub async fn rename(org: i64, label: &str) -> laravel::Result<()> {
    db::query!("UPDATE organizations SET name={label} WHERE id={org}")
        .update()
        .await?;
    Ok(())
}
pub async fn pause(org: i64, paused: bool) -> laravel::Result<bool> {
    let changed = if paused {
        db::query!("INSERT OR IGNORE INTO suspended_orgs(org) VALUES({org})")
            .update()
            .await?
    } else {
        db::query!("DELETE FROM suspended_orgs WHERE org={org}")
            .delete()
            .await?
    };
    Ok(changed > 0)
}
pub async fn demote(org: i64, uid: u64) -> laravel::Result<bool> {
    Ok(db::query!("UPDATE memberships SET role='viewer' WHERE org={org} AND uid={uid} AND active AND role='admin'").update().await?>0)
}
pub async fn revoke(uid: u64) -> laravel::Result<bool> {
    Ok(db::query!(
        "DELETE FROM system_admins WHERE uid={uid} AND (SELECT count(*) FROM system_admins)>1"
    )
    .delete()
    .await?
        > 0)
}

#[derive(db::FromRow, Serialize)]
pub struct Notice {
    id: i64,
    title: String,
    body: String,
    stamp: String,
}
pub async fn notices() -> laravel::Result<Vec<Notice>> {
    db::query!("SELECT id,title,body,datetime(published_at,'+9 hours') stamp FROM system_notices WHERE withdrawn_at IS NULL ORDER BY id DESC").select_as().await
}
pub async fn publish(title: &str, body: &str) -> laravel::Result<Option<i64>> {
    db::query!("INSERT INTO system_notices(title,body) VALUES({title},{body}) RETURNING id")
        .scalar()
        .await
}
pub async fn withdraw(id: i64) -> laravel::Result<bool> {
    Ok(db::query!("UPDATE system_notices SET withdrawn_at=CURRENT_TIMESTAMP WHERE id={id} AND withdrawn_at IS NULL").update().await?>0)
}
