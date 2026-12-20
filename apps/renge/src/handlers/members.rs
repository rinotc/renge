use crate::{models::User, tenant::Policy};
use adapters_sqlite::accounts;
use laravel::{db, prelude::*, view::View};
pub async fn index(user: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let s = crate::tenant::Membership::current(&user, &session).await?;
    user.authorize(Policy::admin, &s).await?;
    let org = s.org;
    let members = accounts::members(org).await?;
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
        let s = crate::tenant::Membership::write(&user, &req).await?;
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
        let uid = accounts::by_email(&email).await?.or_abort(404)?;
        if uid == user.id
            && (role != "admin" || active == 0)
            && accounts::admin_count(org).await? == Some(1)
        {
            return Err(laravel::abort(409));
        }
        accounts::set_membership(org, uid, &role, active).await?;
        Ok(Redirect::to(if uid == user.id {
            "/groups"
        } else {
            "/members"
        }))
    })
    .await
}
