use crate::{
    models::User,
    usecases::system::{self, InitialAdmin},
};
use adapters_sqlite::accounts;
use laravel::{prelude::*, view::View};

pub async fn index(user: Authenticated<User>, session: Session) -> laravel::Result<View> {
    system::authorize(user.id).await?;
    let organizations = accounts::organizations().await?;
    let error: Option<String> = session.get("tenant_error");
    let created: Option<String> = session.get("tenant_created");
    Ok(view(
        "system",
        data! {organizations=>organizations, error=>error, created=>created, system_page=>true},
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
        "new" => InitialAdmin::New {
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
