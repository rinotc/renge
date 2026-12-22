use laravel::db;
use serde::Serialize;

#[derive(db::FromRow, Serialize)]
pub struct Summary {
    organizations: i64,
    paused: i64,
    users: i64,
    understaffed: i64,
}
pub async fn summary() -> laravel::Result<Summary> {
    db::query!(
        "SELECT count(*) organizations,
        (SELECT count(*) FROM suspended_orgs) paused,
        (SELECT count(*) FROM users) users,
        count(*) FILTER (WHERE (SELECT count(*) FROM memberships m
            JOIN account_access a ON a.uid=m.uid WHERE m.org=o.id AND m.active
            AND m.role='admin' AND NOT a.suspended)<2) understaffed
        FROM organizations o"
    )
    .select_one_as()
    .await?
    .ok_or_else(|| laravel::abort(500))
}

pub const PAGE_SIZE: i64 = 20;

#[derive(db::FromRow, Serialize)]
pub struct Organization {
    pub id: i64,
    pub name: String,
    pub paused: i64,
    admins: i64,
    members: i64,
    events: i64,
    total: i64,
}
pub async fn organizations(
    q: &str,
    status: &str,
    low: bool,
    offset: i64,
    id: Option<i64>,
) -> laravel::Result<Vec<Organization>> {
    let limit = PAGE_SIZE;
    db::query!(
        "SELECT count(*) OVER() total,o.id,o.name,s.org IS NOT NULL paused,
 (SELECT count(*) FROM memberships WHERE org=o.id AND active AND role='admin' AND uid NOT IN (SELECT uid FROM account_access WHERE suspended)) admins,
 (SELECT count(*) FROM memberships WHERE org=o.id AND active) members,
 (SELECT count(*) FROM events WHERE org=o.id) events
 FROM organizations o LEFT JOIN suspended_orgs s ON s.org=o.id
 WHERE ({id} IS NULL OR o.id={id}) AND instr(lower(o.name),lower({q}))
 AND ({status}='' OR paused=({status}='paused')) AND (NOT {low} OR admins<2)
 ORDER BY o.id DESC LIMIT {limit} OFFSET {offset}"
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
    total: i64,
}
pub async fn users(
    q: &str,
    status: &str,
    operator: bool,
    offset: i64,
    uid: Option<u64>,
) -> laravel::Result<Vec<Account>> {
    let limit = PAGE_SIZE;
    db::query!(
        "SELECT count(*) OVER() total,id,name,email,s.uid IS NOT NULL operator,a.suspended FROM users JOIN account_access a ON a.uid=id LEFT JOIN system_admins s ON s.uid=id
 WHERE ({uid} IS NULL OR id={uid}) AND (instr(lower(name),lower({q})) OR instr(lower(email),lower({q})))
 AND ({status}='' OR suspended=({status}='paused')) AND (NOT {operator} OR s.uid IS NOT NULL)
 ORDER BY operator DESC,id LIMIT {limit} OFFSET {offset}"
    )
    .select_as()
    .await
}
#[derive(db::FromRow, Serialize)]
pub struct Administrator {
    uid: u64,
    name: String,
    email: String,
    suspended: i64,
}
pub async fn administrators(org: i64) -> laravel::Result<Vec<Administrator>> {
    db::query!(
        "SELECT m.uid,u.name,u.email,a.suspended FROM memberships m
      JOIN users u ON u.id=m.uid JOIN account_access a ON a.uid=m.uid
      WHERE m.org={org} AND m.active AND m.role='admin' ORDER BY a.suspended,u.name,m.uid"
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
    pub needs_successor: i64,
}
pub async fn affiliations(uid: u64) -> laravel::Result<Vec<Affiliation>> {
    db::query!("SELECT m.org,name,m.role,m.active,
    m.active AND m.role='admin' AND NOT EXISTS (
      SELECT 1 FROM memberships n JOIN account_access a ON a.uid=n.uid
      WHERE n.org=m.org AND n.active AND n.role='admin' AND n.uid!=m.uid AND NOT a.suspended
    ) needs_successor FROM memberships m JOIN organizations ON id=m.org WHERE m.uid={uid} ORDER BY name").select_as().await
}
#[derive(db::FromRow, Serialize)]
pub struct Entry {
    actor: String,
    action: String,
    target: String,
    stamp: String,
    total: i64,
}
pub async fn recent_history() -> laravel::Result<Vec<Entry>> {
    db::query!(
        "SELECT coalesce(u.name||' #'||l.actor,'CLI') actor,action,target,
        datetime(l.created_at,'+9 hours') stamp,0 total
        FROM system_log l LEFT JOIN users u ON u.id=l.actor ORDER BY l.id DESC LIMIT 5"
    )
    .select_as()
    .await
}

// Match complete ID tokens in the existing audit format, including the initial administrator.
pub async fn history(
    q: &str,
    org: Option<i64>,
    uid: Option<u64>,
    offset: i64,
) -> laravel::Result<Vec<Entry>> {
    let limit = PAGE_SIZE;
    db::query!("WITH entries AS (
      SELECT l.id,coalesce(u.name||' #'||l.actor,'CLI') actor,action,target,datetime(l.created_at,'+9 hours') stamp
      FROM system_log l LEFT JOIN users u ON u.id=l.actor
    )
    SELECT *, count(*) OVER() total FROM entries
    WHERE instr(lower(actor||' '||action||' '||target||' '||stamp),lower({q}))
      AND ({org} IS NULL OR instr(target||' ','団体 #'||{org}||' ')=1)
      AND ({uid} IS NULL OR target='利用者 #'||{uid}
        OR (action IN ('団体管理者付与','閲覧者に変更','所属変更') AND instr(target||' ',' 利用者 #'||{uid}||' '))
        OR (action='団体作成' AND instr(target||' ',' 管理者 #'||{uid}||' ')))
    ORDER BY id DESC LIMIT {limit} OFFSET {offset}").select_as().await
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
#[derive(db::FromRow, Serialize)]
pub struct NoticeSummary {
    id: i64,
    title: String,
    stamp: String,
    total: i64,
}
pub async fn published(q: &str, offset: i64) -> laravel::Result<Vec<NoticeSummary>> {
    let limit = PAGE_SIZE;
    db::query!(
        "SELECT id,title,datetime(published_at,'+9 hours') stamp,count(*) OVER() total
    FROM system_notices WHERE withdrawn_at IS NULL AND instr(lower(title||' '||body),lower({q}))
    ORDER BY id DESC LIMIT {limit} OFFSET {offset}"
    )
    .select_as()
    .await
}
pub async fn notice(id: i64) -> laravel::Result<Option<Notice>> {
    db::query!("SELECT id,title,body,datetime(published_at,'+9 hours') stamp FROM system_notices WHERE withdrawn_at IS NULL AND id={id}").select_one_as().await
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
