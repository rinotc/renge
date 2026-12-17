use crate::{
    models::User,
    tenant::{Policy, Scope},
};
use laravel::{db, prelude::*, view::View};
use serde::Serialize;
#[derive(db::FromRow, Serialize)]
struct Member {
    uid: u64,
    name: String,
    email: String,
    active: i64,
    role: String,
}
pub async fn index(user: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let s = Scope::current(&user, &session).await?;
    user.authorize(Policy::admin, &s).await?;
    let org = s.org;
    let members=db::query!("SELECT uid,name,email,active,role FROM memberships JOIN users ON users.id=uid WHERE org={org} ORDER BY active DESC,name").select_as::<Member>().await?;
    Ok(view("members", data! {s=>s,members=>members}))
}
#[laravel::input]
struct Membership {
    email: String,
    role: String,
    active: i64,
}
pub async fn set(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let s = Scope::write(&user, &req).await?;
        user.authorize(Policy::admin, &s).await?;
        let Membership {
            email,
            role,
            active,
        } = req.parse::<Membership>()?;
        if !matches!(role.as_str(), "admin" | "staff" | "viewer") || !matches!(active, 0 | 1) {
            return Err(laravel::abort(400));
        }
        let org = s.org;
        let email = email.to_lowercase();
        let uid = db::query!("SELECT id FROM users WHERE email={email}")
            .scalar::<u64>()
            .await?
            .or_abort(404)?;
        if uid == user.id
            && (role != "admin" || active == 0)
            && db::query!(
                "SELECT count(*) FROM memberships WHERE org={org} AND active AND role='admin'"
            )
            .scalar::<i64>()
            .await?
                == Some(1)
        {
            return Err(laravel::abort(409));
        }
        db::query!("INSERT INTO memberships(org,uid,role,active) VALUES({org},{uid},{role},{active}) ON CONFLICT(org,uid) DO UPDATE SET role=excluded.role,active=excluded.active").insert().await?;
        Ok(Redirect::to(if uid == user.id {
            "/groups"
        } else {
            "/members"
        }))
    }).await
}
