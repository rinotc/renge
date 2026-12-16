use crate::{
    events,
    models::User,
    tasks,
    tenant::{Policy, Scope},
};
use laravel::{db, prelude::*, view::View};
use serde::Serialize;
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

#[derive(db::FromRow, Serialize)]
struct Shared {
    id: String,
    owned: i64,
    label: String,
    mode: String,
    accepted: i64,
    headcount: Option<i64>,
    used: i64,
    day: Option<String>,
    status: Option<String>,
    month: Option<i32>,
    end_day: Option<String>,
}
#[derive(db::FromRow, Serialize)]
struct Step {
    share: String,
    title: String,
    anchor: String,
    days: i32,
}
pub async fn index(user: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let s = Scope::current(&user, &session).await?;
    let org = s.org;
    let admin = s.role == "admin";
    let code = if admin {
        db::query!("SELECT code FROM invitations WHERE org={org} AND expires>CURRENT_TIMESTAMP")
            .scalar::<String>()
            .await?
    } else {
        None
    };
    let shares=db::query!("SELECT h.id,h.host={org} AS owned,h.label,h.mode,h.accepted,h.headcount,h.used,CASE WHEN h.mode='合同' AND h.accepted THEN e.status END status,CASE WHEN h.mode='合同' AND h.accepted THEN e.day END day,CASE WHEN h.mode='合同' AND h.accepted THEN e.month END month,CASE WHEN h.mode='合同' AND h.accepted THEN e.end_day END end_day FROM shares h JOIN events e ON e.org=h.host AND e.id=h.event WHERE (h.host={org} OR h.guest={org}) AND (h.accepted OR {admin})").select_as::<Shared>().await?;
    let steps=db::query!("SELECT p.* FROM shared_steps p JOIN shares h ON h.id=p.share WHERE (h.host={org} OR h.guest={org}) AND h.accepted").select_as::<Step>().await?;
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
        let s = Scope::write(&user, &req).await?;
        user.authorize(Policy::admin, &s).await?;
        let org = s.org;
        let f = req.parse::<ShareForm>()?;
        let id = f.id.as_deref().unwrap_or_default();
        let mut dest = "/shares".to_string();
        match f.action.as_str() {
            "invite" => {
                let code = Uuid::new_v4().to_string();
                db::query!("INSERT INTO invitations VALUES({org},{code},datetime('now','+1 day')) ON CONFLICT(org) DO UPDATE SET code=excluded.code,expires=excluded.expires").insert().await?;
            }
            "cancel" => {
                db::query!("DELETE FROM invitations WHERE org={org}")
                    .delete()
                    .await?;
            }
            "offer" => {
                let event = f.event.or_abort(400)?;
                let e = events::find(org, &event).await?;
                let label = f
                    .label
                    .filter(|x| LABELS.contains(&x.as_str()))
                    .or_abort(400)?;
                let code = f.code.or_abort(400)?;
                let guest=db::query!("DELETE FROM invitations WHERE code={code} AND org!={org} AND expires>CURRENT_TIMESTAMP RETURNING org").scalar::<i64>().await?.or_abort(404)?;
                let key = Uuid::new_v4().to_string();
                let mode = if e.kind == "雛形" {
                    "雛形"
                } else {
                    "合同"
                };
                if db::query!("INSERT OR IGNORE INTO shares(id,host,event,guest,label,mode) VALUES({key},{org},{event},{guest},{label},{mode})").update().await?==0{return Err(laravel::abort(409))}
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
                        db::query!("INSERT INTO shared_steps VALUES({key},{title},{anchor},{days})")
                            .insert()
                            .await?;
                    }
                }
            }
            "revoke" => {
                if db::query!("DELETE FROM shares WHERE id={id} AND (host={org} OR guest={org})")
                    .delete()
                    .await?
                    == 0
                {
                    return Err(laravel::abort(404));
                }
            }
            "accept" => {
                if db::query!(
                    "UPDATE shares SET accepted=1 WHERE id={id} AND guest={org} AND NOT accepted"
                )
                .update()
                .await?
                    == 0
                {
                    return Err(laravel::abort(404));
                }
            }
            "count" => {
                let n = f
                    .headcount
                    .filter(|n| (0..=9999).contains(n))
                    .or_abort(400)?;
                if db::query!("UPDATE shares SET headcount={n} WHERE id={id} AND guest={org} AND mode='合同' AND accepted").update().await?==0{return Err(laravel::abort(404))}
            }
            "import" => {
                let year = f.year.filter(|y| (1900..=2200).contains(y)).or_abort(400)?;
                let title=db::query!("UPDATE shares SET used=1 WHERE id={id} AND guest={org} AND mode='雛形' AND accepted AND NOT used RETURNING label").scalar::<String>().await?.or_abort(404)?;
                let event = Uuid::new_v4().to_string();
                db::query!("INSERT INTO events(org,id,title,year,status,kind) VALUES({org},{event},{title},{year},'未定','雛形')").insert().await?;
                db::query!("INSERT INTO tasks(org,event,id,title,anchor,offset_days,state) SELECT {org},{event},lower(hex(randomblob(16))),title,anchor,days,'未着手' FROM shared_steps WHERE share={id}").insert().await?;
                dest = format!("/events/{event}");
            }
            _ => return Err(laravel::abort(400)),
        }
        Ok(Redirect::to(dest))
    }).await
}
