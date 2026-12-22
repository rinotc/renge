use crate::{
    models::User,
    usecases::system::{self, InitialAdmin},
};
use adapters_sqlite::accounts;
use laravel::{prelude::*, view::View};

use adapters_sqlite::system as ops;
#[laravel::query]
pub struct Filter {
    q: Option<String>,
    org: Option<i64>,
    uid: Option<u64>,
}
pub async fn index(
    user: Authenticated<User>,
    session: Session,
    Query(f): Query<Filter>,
) -> laravel::Result<View> {
    system::authorize(user.id).await?;
    let q = f.q.unwrap_or_default();
    let organizations = ops::organizations(q.trim()).await?;
    let users = ops::users(q.trim()).await?;
    let history = ops::history().await?;
    let members = match f.org {
        Some(id) => accounts::members(id).await?,
        None => vec![],
    };
    let affiliations = match f.uid {
        Some(id) => ops::affiliations(id).await?,
        None => vec![],
    };
    let paused = organizations.iter().filter(|o| o.paused == 1).count();
    let actor = user.id;
    let error: Option<String> = session.get("tenant_error");
    let created: Option<String> = session.get("tenant_created");
    let notices = adapters_sqlite::system::notices().await?;
    Ok(view(
        "system",
        data! {local=>super::access::local_password(),notices=>notices,organizations=>organizations,paused=>paused,q=>q,users=>users,history=>history,actor=>actor,org_id=>f.org,uid=>f.uid,members=>members,affiliations=>affiliations, error=>error, created=>created, system_page=>true},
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
        Ok(()) => session.flash("tenant_created", form.organization.trim()),
        Err(message) => session.flash("tenant_error", message),
    }
    Ok(Redirect::to("/system"))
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
pub async fn change(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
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
    system::change(user.id, change).await?;
    Ok(Redirect::to("/system#history"))
}
