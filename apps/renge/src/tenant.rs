use crate::models::User;
use laravel::{auth::policy, db, prelude::*, view::View};
use serde::Serialize;

#[derive(db::FromRow, Serialize)]
pub struct Scope {
    pub org: i64,
    pub uid: u64,
    pub role: String,
    pub name: String,
}
pub struct Policy;
#[policy]
impl Policy {
    pub fn admin(user: &User, s: &Scope) -> bool {
        user.id == s.uid && s.role == "admin"
    }
    pub fn create(user: &User, s: &Scope) -> bool {
        user.id == s.uid && s.role != "viewer"
    }
    pub fn edit(user: &User, s: &Scope, event: &crate::events::Event) -> bool {
        user.id == s.uid
            && event.org == s.org
            && (s.role == "admin" || (s.role == "staff" && event.owner == Some(s.uid)))
    }
}
impl Scope {
    pub(crate) async fn load(user: &User, org: i64) -> laravel::Result<Self> {
        let uid = user.id;
        db::query!("SELECT org,uid,role,name FROM memberships JOIN organizations ON id=org WHERE uid={uid} AND org={org} AND active=1").select_one_as().await?.or_abort(403)
    }
    pub async fn current(user: &User, session: &Session) -> laravel::Result<Self> {
        Self::load(user, session.get("org").or_abort(403)?).await
    }
    pub async fn write(user: &User, req: &Request) -> laravel::Result<Self> {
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
    Scope::load(&user, org).await?;
    req.session()?.forget("preview");
    req.session()?.put("org", org);
    req.session()?.regenerate_token()?;
    Ok(Redirect::to("/"))
}
pub async fn choices(user: Authenticated<User>) -> laravel::Result<View> {
    let uid = user.id;
    let groups=db::query!("SELECT org,uid,role,name FROM memberships JOIN organizations ON id=org WHERE uid={uid} AND active=1 ORDER BY name").select_as::<Scope>().await?;
    Ok(view("groups", data! {groups=>groups}))
}
