use laravel::db;
use serde::Serialize;
#[derive(db::FromRow, Serialize)]
pub struct Scope {
    pub org: i64,
    pub uid: u64,
    pub role: String,
    pub name: String,
}
#[derive(db::FromRow, Serialize)]
pub struct Member {
    uid: u64,
    name: String,
    email: String,
    active: i64,
    role: String,
}

pub async fn membership(uid: u64, org: i64) -> laravel::Result<Option<Scope>> {
    db::query!("SELECT org,uid,role,name FROM memberships JOIN organizations ON id=org WHERE uid={uid} AND org={org} AND active=1").select_one_as().await
}
pub async fn groups(uid: u64) -> laravel::Result<Vec<Scope>> {
    db::query!("SELECT org,uid,role,name FROM memberships JOIN organizations ON id=org WHERE uid={uid} AND active=1 ORDER BY name").select_as().await
}
pub async fn members(org: i64) -> laravel::Result<Vec<Member>> {
    db::query!("SELECT uid,name,email,active,role FROM memberships JOIN users ON users.id=uid WHERE org={org} ORDER BY active DESC,name").select_as().await
}
pub async fn by_email(email: &str) -> laravel::Result<Option<u64>> {
    db::query!("SELECT id FROM users WHERE email={email}")
        .scalar()
        .await
}
pub async fn google_user(subject: &str) -> laravel::Result<Option<u64>> {
    db::query!("SELECT uid FROM google_accounts WHERE subject={subject}")
        .scalar()
        .await
}
pub async fn link_google(subject: &str, uid: u64) -> laravel::Result<()> {
    db::query!("INSERT INTO google_accounts(subject,uid) VALUES({subject},{uid})")
        .insert()
        .await?;
    Ok(())
}
pub async fn admin_count(org: i64) -> laravel::Result<Option<i64>> {
    db::query!("SELECT count(*) FROM memberships WHERE org={org} AND active AND role='admin'")
        .scalar()
        .await
}
pub async fn set_membership(org: i64, uid: u64, role: &str, active: i64) -> laravel::Result<()> {
    db::query!("INSERT INTO memberships(org,uid,role,active) VALUES({org},{uid},{role},{active}) ON CONFLICT(org,uid) DO UPDATE SET role=excluded.role,active=excluded.active").insert().await?;
    Ok(())
}
pub async fn create_group(label: &str) -> laravel::Result<Option<i64>> {
    db::query!("INSERT INTO organizations(name) VALUES({label}) RETURNING id")
        .scalar()
        .await
}

pub async fn is_system_admin(uid: u64) -> laravel::Result<bool> {
    Ok(db::query!("SELECT uid FROM system_admins WHERE uid={uid}")
        .scalar::<u64>()
        .await?
        .is_some())
}

pub async fn grant_system_admin(uid: u64) -> laravel::Result<()> {
    db::query!("INSERT INTO system_admins(uid) VALUES({uid}) ON CONFLICT(uid) DO NOTHING")
        .insert()
        .await?;
    Ok(())
}

#[derive(db::FromRow, Serialize)]
pub struct Organization {
    id: i64,
    name: String,
    admins: i64,
}

pub async fn organizations() -> laravel::Result<Vec<Organization>> {
    db::query!("SELECT id,name,(SELECT count(*) FROM memberships WHERE org=organizations.id AND active=1 AND role='admin') AS admins FROM organizations ORDER BY id DESC").select_as().await
}

pub async fn group_exists(name: &str) -> laravel::Result<bool> {
    Ok(db::query!("SELECT id FROM organizations WHERE name={name}")
        .scalar::<i64>()
        .await?
        .is_some())
}

pub async fn record_creation(org: i64, actor: u64, admin: u64) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO tenant_creations(org,actor,initial_admin) VALUES({org},{actor},{admin})"
    )
    .insert()
    .await?;
    Ok(())
}
