use laravel::db;
use serde::Serialize;

#[derive(db::FromRow)]
pub struct Access {
    pub generation: i64,
    pub suspended: i64,
    pub admin: i64,
    pub factor: Option<String>,
}
pub async fn access(uid: u64) -> laravel::Result<Option<Access>> {
    db::query!(
        "SELECT generation,suspended,factor,
        (EXISTS(SELECT 1 FROM system_admins WHERE uid={uid}) OR
         EXISTS(SELECT 1 FROM memberships WHERE uid={uid} AND active AND role='admin')) admin
        FROM account_access WHERE uid={uid}"
    )
    .select_one_as()
    .await
}
pub async fn suspend(uid: u64, suspended: bool) -> laravel::Result<bool> {
    Ok(db::query!(
        "UPDATE account_access SET suspended={suspended},generation=generation+1
        WHERE uid={uid} AND suspended!={suspended}
        AND (NOT {suspended} OR NOT EXISTS(
           SELECT 1 FROM memberships m WHERE m.uid={uid} AND m.role='admin' AND m.active
           AND NOT EXISTS(SELECT 1 FROM memberships n JOIN account_access a ON a.uid=n.uid
             WHERE n.org=m.org AND n.active AND n.role='admin' AND n.uid!={uid} AND NOT a.suspended)
        ))"
    )
    .update()
    .await?
        > 0)
}
pub async fn reset_factor(uid: u64) -> laravel::Result<bool> {
    Ok(db::query!(
        "UPDATE account_access SET generation=generation+1,factor=NULL,last_step=-1 WHERE uid={uid}"
    )
    .update()
    .await?
        > 0)
}
pub async fn verify_step(
    uid: u64,
    generation: i64,
    factor: &str,
    step: i64,
) -> laravel::Result<bool> {
    Ok(db::query!(
        "UPDATE account_access SET factor={factor},last_step={step}
        WHERE uid={uid} AND NOT suspended AND generation={generation}
        AND (factor IS NULL OR factor={factor}) AND last_step<{step}"
    )
    .update()
    .await?
        > 0)
}

#[derive(db::FromRow, Serialize)]
pub struct Invite {
    id: i64,
    email: String,
    expiry: String,
}
pub async fn pending(org: i64) -> laravel::Result<Vec<Invite>> {
    db::query!(
        "SELECT id,email,datetime(expires,'+9 hours') expiry FROM member_invites
        WHERE org={org} AND expires>CURRENT_TIMESTAMP ORDER BY id DESC"
    )
    .select_as()
    .await
}
pub async fn issue(
    org: i64,
    issuer: u64,
    email: &str,
    digest: &str,
) -> laravel::Result<Option<i64>> {
    db::query!("INSERT INTO member_invites(org,issuer,email,digest,expires)
        SELECT {org},{issuer},{email},{digest},datetime('now','+72 hours')
        WHERE NOT EXISTS(SELECT 1 FROM memberships m JOIN users u ON u.id=m.uid
            WHERE org={org} AND u.email={email} AND active)
        ON CONFLICT(org,email) DO UPDATE SET issuer=excluded.issuer,digest=excluded.digest,expires=excluded.expires
        RETURNING id").scalar().await
}
pub async fn cancel(org: i64, id: i64) -> laravel::Result<bool> {
    Ok(
        db::query!("DELETE FROM member_invites WHERE org={org} AND id={id}")
            .delete()
            .await?
            > 0,
    )
}
pub async fn redeem(uid: u64, digest: &str) -> laravel::Result<Option<i64>> {
    db::query!("DELETE FROM member_invites WHERE digest={digest} AND expires>CURRENT_TIMESTAMP
        AND email=(SELECT email FROM users WHERE id={uid})
        AND org NOT IN (SELECT org FROM suspended_orgs)
        AND EXISTS(SELECT 1 FROM memberships m JOIN account_access a ON a.uid=m.uid
          WHERE m.org=member_invites.org AND m.uid=issuer AND m.role='admin' AND m.active AND NOT a.suspended)
        RETURNING org").scalar().await
}
pub async fn join(org: i64, uid: u64) -> laravel::Result<bool> {
    Ok(db::query!(
        "INSERT INTO memberships(org,uid,role,active) VALUES({org},{uid},'viewer',1)
        ON CONFLICT(org,uid) DO UPDATE SET role='viewer',active=1 WHERE NOT active"
    )
    .update()
    .await?
        > 0)
}

pub async fn destination(uid: u64, digest: &str) -> laravel::Result<Option<String>> {
    db::query!("SELECT name FROM member_invites JOIN organizations ON organizations.id=member_invites.org
        WHERE digest={digest} AND expires>CURRENT_TIMESTAMP AND email=(SELECT email FROM users WHERE id={uid})
        AND org NOT IN (SELECT org FROM suspended_orgs)").scalar().await
}

pub async fn issue_recovery(uid: u64, digest: &str) -> laravel::Result<bool> {
    Ok(db::query!("INSERT INTO recovery_codes(uid,digest,generation,expires)
        SELECT uid,{digest},generation,datetime('now','+10 minutes') FROM account_access
        WHERE uid={uid} AND uid IN (SELECT uid FROM system_admins) AND NOT suspended AND factor IS NOT NULL
        ON CONFLICT(uid) DO UPDATE SET digest=excluded.digest,generation=excluded.generation,expires=excluded.expires").update().await?>0)
}
pub async fn consume_recovery(digest: &str) -> laravel::Result<Option<u64>> {
    db::query!(
        "DELETE FROM recovery_codes WHERE digest={digest} AND expires>CURRENT_TIMESTAMP
        AND EXISTS(SELECT 1 FROM account_access a JOIN system_admins s ON s.uid=a.uid
                   WHERE a.uid=recovery_codes.uid AND a.generation=recovery_codes.generation
                   AND NOT a.suspended AND a.factor IS NOT NULL) RETURNING uid"
    )
    .scalar()
    .await
}
