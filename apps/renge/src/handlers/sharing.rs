use crate::{
    handlers::{events, tasks},
    models::User,
    tenant::Policy,
};
use adapters_sqlite::sharing;
use laravel::{db, prelude::*, view::View};
use uuid::Uuid;

const LABELS: [&str; 7] = [
    "総会",
    "合宿",
    "大会",
    "研修会",
    "合同練習",
    "祝賀会",
    "行事",
];
const STEPS: [&str; 7] = [
    "会場確認",
    "参加確認",
    "申請",
    "入金確認",
    "資料確認",
    "当日運営",
    "振り返り",
];

pub async fn index(user: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let s = crate::tenant::Membership::current(&user, &session).await?;
    let org = s.org;
    let admin = s.role == "admin";
    let code = if admin {
        sharing::invitation(org).await?
    } else {
        None
    };
    let shares = sharing::shares(org, admin).await?;
    let steps = sharing::steps(org).await?;
    Ok(view(
        "shares",
        data! {s=>s,shares=>shares,steps=>steps,code=>code},
    ))
}
#[laravel::input]
struct ShareForm {
    action: String,
    id: Option<String>,
    event: Option<String>,
    code: Option<String>,
    label: Option<String>,
    headcount: Option<i32>,
    year: Option<i32>,
}
pub async fn update(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let s = crate::tenant::Membership::write(&user, &req).await?;
        user.authorize(Policy::admin, &s).await?;
        let org = s.org;
        let f = req.parse::<ShareForm>()?;
        let id = f.id.as_deref().unwrap_or_default();
        let mut dest = "/shares".to_string();
        match f.action.as_str() {
            "invite" => {
                let code = Uuid::new_v4().to_string();
                sharing::invite(org, &code).await?;
            }
            "cancel" => {
                sharing::cancel(org).await?;
            }
            "offer" => {
                let event = f.event.or_abort(400)?;
                let e = events::find(org, &event).await?;
                let label = f
                    .label
                    .filter(|x| LABELS.contains(&x.as_str()))
                    .or_abort(400)?;
                let code = f.code.or_abort(400)?;
                let guest = sharing::claim(org, &code).await?.or_abort(404)?;
                let key = Uuid::new_v4().to_string();
                let mode = if e.kind == "雛形" {
                    "雛形"
                } else {
                    "合同"
                };
                if !sharing::offer(org, &key, &event, guest, &label, mode).await? {
                    return Err(laravel::abort(409));
                }
                if mode == "雛形" {
                    for t in tasks::list(org, &event).await? {
                        if !["開催日", "外部締切", "内部締切", "支払期限", "要項公開日"]
                            .contains(&t.anchor.as_str())
                        {
                            continue;
                        }
                        let title = if STEPS.contains(&t.title.as_str()) {
                            t.title.as_str()
                        } else {
                            "準備"
                        };
                        let anchor = t.anchor;
                        let days = t.offset_days;
                        sharing::step(&key, title, &anchor, days).await?;
                    }
                }
            }
            "revoke" => {
                if !sharing::revoke(org, id).await? {
                    return Err(laravel::abort(404));
                }
            }
            "accept" => {
                if !sharing::accept(org, id).await? {
                    return Err(laravel::abort(404));
                }
            }
            "count" => {
                let n = f
                    .headcount
                    .filter(|n| (0..=9999).contains(n))
                    .or_abort(400)?;
                if !sharing::count(org, id, n).await? {
                    return Err(laravel::abort(404));
                }
            }
            "import" => {
                let year = f.year.filter(|y| (1900..=2200).contains(y)).or_abort(400)?;
                let title = sharing::claim_template(org, id).await?.or_abort(404)?;
                let event = Uuid::new_v4().to_string();
                sharing::import(org, &event, &title, year, id).await?;
                dest = format!("/events/{event}");
            }
            _ => return Err(laravel::abort(400)),
        }
        Ok(Redirect::to(dest))
    })
    .await
}
