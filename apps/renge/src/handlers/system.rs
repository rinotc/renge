use crate::{
    models::User,
    usecases::system::{self, InitialAdmin},
};
use adapters_sqlite::system as ops;
use laravel::{prelude::*, view::View};

use serde::Serialize;

#[laravel::query]
#[derive(Clone, Serialize)]
pub struct Filter {
    q: Option<String>,
    status: Option<String>,
    flag: Option<String>,
    page: Option<u32>,
    org: Option<i64>,
    uid: Option<u64>,
}
impl Filter {
    fn offset(&self) -> i64 {
        i64::from(self.page.unwrap_or(1).saturating_sub(1)) * ops::PAGE_SIZE
    }
    fn search(&self) -> &str {
        self.q.as_deref().unwrap_or_default().trim()
    }
    fn status(&self) -> &str {
        self.status.as_deref().unwrap_or_default()
    }
    fn list(&self, name: &str, rows: impl Serialize, session: &Session) -> View {
        let message: Option<String> = session.get("system_message");
        let page = self.page.unwrap_or(1).max(1);
        let link = |page| {
            Self {
                page: Some(page),
                ..self.clone()
            }
            .suffix()
        };
        view(
            name,
            data! {
                system_page=>true, rows=>rows, filter=>self, message=>message,
                suffix=>self.suffix(), offset=>self.offset(), size=>ops::PAGE_SIZE,
                previous=>link(page-1), next=>link(page.saturating_add(1))
            },
        )
    }
    fn suffix(&self) -> String {
        let query = serde_urlencoded::to_string(self).expect("flat query fields");
        if query.is_empty() {
            String::new()
        } else {
            format!("?{query}")
        }
    }
}

pub async fn index(user: Authenticated<User>) -> laravel::Result<View> {
    system::authorize(user.id).await?;
    let summary = ops::summary().await?;
    let history = ops::recent_history().await?;
    Ok(view(
        "system",
        data! {system_page=>true,summary=>summary,history=>history},
    ))
}
pub async fn new_org(user: Authenticated<User>, session: Session) -> laravel::Result<View> {
    system::authorize(user.id).await?;
    let error: Option<String> = session.get("tenant_error");
    Ok(view(
        "system_create",
        data! {system_page=>true,local=>super::access::local_password(),error=>error},
    ))
}
pub async fn new_notice(user: Authenticated<User>) -> laravel::Result<View> {
    system::authorize(user.id).await?;
    Ok(view("system_publish", data! {system_page=>true}))
}

pub async fn organizations(
    user: Authenticated<User>,
    session: Session,
    Query(f): Query<Filter>,
) -> laravel::Result<View> {
    system::authorize(user.id).await?;
    let rows = ops::organizations(
        f.search(),
        f.status(),
        f.flag.as_deref() == Some("low"),
        f.offset(),
        None,
    )
    .await?;
    Ok(f.list("system_organizations", rows, &session))
}
pub async fn users(
    user: Authenticated<User>,
    session: Session,
    Query(f): Query<Filter>,
) -> laravel::Result<View> {
    system::authorize(user.id).await?;
    let rows = ops::users(
        f.search(),
        f.status(),
        f.flag.as_deref() == Some("operator"),
        f.offset(),
        None,
    )
    .await?;
    Ok(f.list("system_users", rows, &session))
}
pub async fn notices(
    user: Authenticated<User>,
    session: Session,
    Query(f): Query<Filter>,
) -> laravel::Result<View> {
    system::authorize(user.id).await?;
    let rows = ops::published(f.search(), f.offset()).await?;
    Ok(f.list("system_notices", rows, &session))
}
pub async fn history(
    user: Authenticated<User>,
    session: Session,
    Query(f): Query<Filter>,
) -> laravel::Result<View> {
    system::authorize(user.id).await?;
    let rows = ops::history(f.search(), f.org, f.uid, f.offset()).await?;
    Ok(f.list("system_history", rows, &session))
}
pub async fn organization(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
    Query(f): Query<Filter>,
) -> laravel::Result<View> {
    system::authorize(user.id).await?;
    let item = ops::organizations("", "", false, 0, Some(id))
        .await?
        .pop()
        .or_abort(404)?;
    let members = ops::administrators(id).await?;
    let created: Option<String> = session.get("tenant_created");
    let message: Option<String> = session.get("system_message");
    Ok(view(
        "system_organization",
        data! {system_page=>true,item=>item,suffix=>f.suffix(),message=>message,members=>members,created=>created},
    ))
}
pub async fn account(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<u64>,
    Query(f): Query<Filter>,
) -> laravel::Result<View> {
    system::authorize(user.id).await?;
    let item = ops::users("", "", false, 0, Some(id))
        .await?
        .pop()
        .or_abort(404)?;
    let affiliations = ops::affiliations(id).await?;
    let blocked = affiliations.iter().any(|a| a.needs_successor != 0);
    let message: Option<String> = session.get("system_message");
    Ok(view(
        "system_account",
        data! {system_page=>true,item=>item,suffix=>f.suffix(),message=>message,affiliations=>affiliations,blocked=>blocked,actor=>user.id},
    ))
}
pub async fn notice(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
    Query(f): Query<Filter>,
) -> laravel::Result<View> {
    system::authorize(user.id).await?;
    let item = ops::notice(id).await?.or_abort(404)?;

    let message: Option<String> = session.get("system_message");
    Ok(view(
        "system_notice",
        data! {system_page=>true,item=>item,suffix=>f.suffix(),message=>message},
    ))
}
#[laravel::input]
struct Tenant {
    organization: String,
    email: String,
    mode: String,
    name: Option<String>,
    password: Option<String>,
}

pub async fn store(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    system::authorize(user.id).await?;
    let form = req.parse::<Tenant>()?;
    let admin = match form.mode.as_str() {
        "existing" => InitialAdmin::Existing,
        "new" if super::access::local_password() => InitialAdmin::New {
            name: form.name.unwrap_or_default(),
            password: form.password.unwrap_or_default(),
        },
        _ => return Err(laravel::abort(400)),
    };
    let session = req.session()?;
    match system::provision(user.id, &form.organization, &form.email, admin).await? {
        Ok(id) => {
            session.flash("tenant_created", form.organization.trim());
            return Ok(Redirect::to(format!("/system/organizations/{id}")));
        }
        Err(message) => session.flash("tenant_error", message),
    }
    Ok(Redirect::to("/system/organizations/new"))
}
#[laravel::input]
struct Update {
    action: String,
    title: Option<String>,
    body: Option<String>,
    notice: Option<i64>,
    org: Option<i64>,
    uid: Option<u64>,
    label: Option<String>,
    email: Option<String>,
}
pub async fn change(
    user: Authenticated<User>,
    Query(filter): Query<Filter>,
    req: Request,
) -> laravel::Result<Redirect> {
    use system::Change;
    system::authorize(user.id).await?;
    let f = req.parse::<Update>()?;
    let change = match f.action.as_str() {
        "suspend" | "restore" => Change::Suspend(f.uid.or_abort(400)?, f.action == "suspend"),
        "publish" => Change::Publish(
            f.title.as_deref().or_abort(400)?,
            f.body.as_deref().or_abort(400)?,
        ),
        "withdraw" => Change::Withdraw(f.notice.or_abort(400)?),
        "rename" => Change::Rename(f.org.or_abort(400)?, f.label.as_deref().or_abort(400)?),
        "pause" | "resume" => Change::Pause(f.org.or_abort(400)?, f.action == "pause"),
        "promote" => Change::Promote(f.org.or_abort(400)?, f.email.as_deref().or_abort(400)?),
        "demote" => Change::Demote(f.org.or_abort(400)?, f.uid.or_abort(400)?),
        "grant" | "revoke" => Change::Operator(f.uid.or_abort(400)?, f.action == "grant"),
        _ => return Err(laravel::abort(400)),
    };
    let destination = match &change {
        Change::Suspend(uid, _) | Change::Operator(uid, _) => format!("/system/users/{uid}"),
        Change::Publish(..) | Change::Withdraw(_) => "/system/notices".to_owned(),
        Change::Rename(id, _)
        | Change::Pause(id, _)
        | Change::Promote(id, _)
        | Change::Demote(id, _) => format!("/system/organizations/{id}"),
    };
    system::change(user.id, change).await?;
    req.session()?
        .flash("system_message", "変更を反映しました。");
    Ok(Redirect::to(destination + &filter.suffix()))
}
