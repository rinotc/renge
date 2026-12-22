use crate::models::User;
use adapters_sqlite::accounts;
pub use adapters_sqlite::accounts::Scope;
use laravel::{auth::policy, prelude::*, view::View};

pub struct Policy;
#[policy]
impl Policy {
    pub fn admin(user: &User, s: &Scope) -> bool {
        user.id == s.uid && s.role == "admin"
    }
    pub fn create(user: &User, s: &Scope) -> bool {
        user.id == s.uid && s.role != "viewer"
    }
    pub fn edit(user: &User, s: &Scope, event: &domains_event::schedule::Event) -> bool {
        user.id == s.uid && event.can_edit(s.org, s.uid, &s.role)
    }
}
pub struct Membership;
impl Membership {
    pub(crate) async fn load(user: &User, org: i64) -> laravel::Result<Scope> {
        let uid = user.id;
        accounts::membership(uid, org).await?.or_abort(403)
    }
    pub async fn current(user: &User, session: &Session) -> laravel::Result<Scope> {
        Self::load(user, session.get("org").or_abort(403)?).await
    }
    pub async fn write(user: &User, req: &Request) -> laravel::Result<Scope> {
        let s = Self::current(user, req.session()?).await?;
        if s.org != req.parse::<Choice>()?.org {
            return Err(laravel::abort(403));
        }
        Ok(s)
    }
}
#[laravel::input]
struct Choice {
    org: i64,
}
pub async fn select(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    let org = req.parse::<Choice>()?.org;
    Membership::load(&user, org).await?;
    req.session()?.forget("preview");
    req.session()?.put("org", org);
    req.session()?.regenerate_token()?;
    Ok(Redirect::to("/"))
}
pub async fn choices(user: Authenticated<User>) -> laravel::Result<View> {
    let uid = user.id;
    let groups = accounts::groups(uid).await?;
    let system_admin = accounts::is_system_admin(uid).await?;
    let notices = adapters_sqlite::system::notices().await?;
    Ok(view(
        "groups",
        data! {notices=>notices,groups=>groups,system_admin=>system_admin},
    ))
}
