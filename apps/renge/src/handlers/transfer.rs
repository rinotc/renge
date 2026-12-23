use crate::usecases::transfer::{self, Destination, Preview, Row, TransferError};
use crate::{
    handlers::{
        events::{Event, find},
        tasks,
    },
    models::User,
    tenant::{Policy, Scope},
};
use adapters_sqlite::transfer::SqliteSchedule;
use laravel::{db, prelude::*, view::View};
use uuid::Uuid;

fn http_error(error: TransferError<laravel::Error>) -> laravel::Error {
    match error {
        TransferError::Invalid => laravel::abort(400),
        TransferError::Forbidden => laravel::abort(403),
        TransferError::Missing => laravel::abort(404),
        TransferError::Conflict => laravel::abort(409),
        TransferError::Storage(error) => error,
        TransferError::Serialization(error) => error.into(),
    }
}
#[laravel::input]
struct Selection {
    ids: Vec<String>,
    months: u32,
    nonce: String,
}
#[laravel::input]
struct Confirm {
    nonce: String,
}
async fn render(req: &Request, s: Scope, copy: bool, rows: Vec<Row>) -> laravel::Result<View> {
    let nonce = req.parse::<Confirm>()?.nonce;
    if Uuid::parse_str(&nonce).is_err() {
        return Err(laravel::abort(400));
    }
    let plan = Preview {
        nonce,
        copy,
        uid: s.uid,
        org: s.org,
        rows,
    };
    req.session()?.put("preview", &plan);
    Ok(view(
        "preview",
        data! {s=>s,plan=>plan,members=>adapters_sqlite::events::members(s.org).await?},
    ))
}
pub async fn change(s: Scope, after: Event, req: &Request) -> laravel::Result<View> {
    let before = find(s.org, &after.id).await?;
    let old = tasks::list(s.org, &after.id).await?;

    render(req, s, false, vec![transfer::change(before, after, old)]).await
}
pub async fn preview(user: Authenticated<User>, req: Request) -> laravel::Result<View> {
    let s = crate::tenant::Membership::write(&user, &req).await?;
    user.authorize(Policy::admin, &s).await?;
    let f = req.parse::<Selection>()?;

    if Uuid::parse_str(&f.nonce).is_err() {
        return Err(laravel::abort(400));
    }
    let rows = transfer::preview(&SqliteSchedule, s.org, f.ids, f.months)
        .await
        .map_err(http_error)?;
    render(&req, s, true, rows).await
}
pub async fn confirm(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    let nonce = req.parse::<Confirm>()?.nonce;
    let session = req.session()?;
    let plan: Preview = session.get("preview").or_abort(409)?;
    db::transaction(async |_| {
        let s = crate::tenant::Membership::write(&user, &req).await?;

        if plan.org == s.org && !plan.copy {
            for row in &plan.rows {
                super::events::validate_members(&row.after).await?;
            }
        }
        let destination = transfer::confirm(&SqliteSchedule, &plan, s.org, s.uid, &nonce, &s.role)
            .await
            .map_err(http_error)?;
        let dest = match destination {
            Destination::Year(year) => format!("/events?year={year}"),
            Destination::Event(id) => format!("/events/{id}"),
        };
        session.forget("preview");
        Ok(Redirect::to(dest))
    })
    .await
}
