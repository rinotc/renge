use crate::usecases::digest;
use crate::{
    models::User,
    tenant::{Membership, Policy},
};
use adapters_sqlite::{access, system};
use laravel::{db, prelude::*};
use libs_shared_primitive::email::Email;
use uuid::Uuid;

#[laravel::input]
struct Invitation {
    email: Option<String>,
    cancel: Option<i64>,
}
pub async fn manage(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    let token = db::transaction(async |_| {
        let scope = Membership::write(&user, &req).await?;
        user.authorize(Policy::admin, &scope).await?;
        let org = scope.org;
        let form = req.parse::<Invitation>()?;
        let (action, id, token) = if let Some(id) = form.cancel {
            if !access::cancel(org, id).await? {
                return Err(laravel::abort(409));
            }
            ("招待取消", id, None)
        } else {
            let email = form.email.or_abort(400)?.trim().to_lowercase();
            if Email::try_new(email.clone()).is_err() {
                return Err(laravel::abort(400));
            }
            let token = Uuid::new_v4().to_string();
            let id = access::issue(org, user.id, &email, &digest(&token))
                .await?
                .or_abort(409)?;
            ("招待発行", id, Some((org, token)))
        };
        system::record(Some(user.id), action, &format!("団体 #{org} 招待 #{id}")).await?;
        Ok(token)
    })
    .await?;
    if let Some(token) = token {
        req.session()?.flash("invitation", token);
    }
    Ok(Redirect::to("/members"))
}
#[laravel::input]
struct Accept {
    token: String,
}
pub async fn accept(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    let token = req.parse::<Accept>()?.token;
    db::transaction(async |_| {
        let uid = user.id;
        let org = access::redeem(uid, &digest(token.trim()))
            .await?
            .or_abort(403)?;
        if !access::join(org, uid).await? {
            return Err(laravel::abort(409));
        }
        system::record(Some(uid), "招待承諾", &format!("団体 #{org}")).await
    })
    .await?;
    Ok(Redirect::to("/groups"))
}

pub async fn preview(
    user: Authenticated<User>,
    req: Request,
) -> laravel::Result<laravel::view::View> {
    let token = req.parse::<Accept>()?.token;
    let name = access::destination(user.id, &digest(token.trim())).await?;
    Ok(view(
        "join",
        data! {name=>name,token=>token,email=>user.email},
    ))
}
