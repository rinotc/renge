use crate::{
    handlers::{events, tasks::Task},
    models::User,
    tenant::Policy,
};
use adapters_sqlite::handover;
use laravel::{db, prelude::*};
use uuid::Uuid;

#[laravel::input]
struct Feedback {
    body: Option<String>,
    review: Option<String>,
    decision: Option<String>,
    template: Option<String>,
    days: Option<String>,
}
pub async fn save(
    user: Authenticated<User>,
    Params(event): Params<String>,
    req: Request,
) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let s = crate::tenant::Membership::write(&user, &req).await?;
        user.authorize(Policy::create, &s).await?;
        let org = s.org;
        let uid = s.uid;
        events::find(org, &event).await?;
        let f = req.parse::<Feedback>()?;
        if let Some(id) = f.review {
            user.authorize(Policy::admin, &s).await?;
            let decision = f
                .decision
                .filter(|d| matches!(d.as_str(), "採用" | "見送り"))
                .or_abort(400)?;
            let body = handover::decide(org, &event, &id, &decision)
                .await?
                .or_abort(409)?;
            if decision == "採用" {
                let target = f.template.or_abort(400)?;
                let template = events::find(org, &target).await?;
                if template.kind != "雛形" {
                    return Err(laravel::abort(400));
                }
                let days = f
                    .days
                    .as_deref()
                    .unwrap_or("30")
                    .parse::<i32>()
                    .ok()
                    .filter(|n| (0..=3650).contains(n))
                    .or_abort(400)?;
                let task = Task {
                    event: target.clone(),
                    id: String::new(),
                    title: "振り返りの確認".into(),
                    role: None,
                    leader: None,
                    assistant: None,
                    anchor: "開催日".into(),
                    offset_days: -days,
                    due: crate::calendar::deadline(template.day.as_deref(), -days),
                    state: "未着手".into(),
                    steps: Some(body),
                    url: None,
                    checked: "[]".into(),
                };
                adapters_sqlite::tasks::insert(&task, s.org, s.uid, &target).await?;
            }
        } else {
            let body = f.body.filter(|b| b.chars().count() <= 2000).or_abort(400)?;
            let id = Uuid::new_v4().to_string();
            handover::add(org, &event, &id, &body, uid).await?;
        }
        Ok(Redirect::to(format!("/events/{event}/reviews")))
    })
    .await
}
