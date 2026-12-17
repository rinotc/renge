use app::models::User;
use laravel::{db, testing::prelude::*};
use serde_json::json;
#[laravel::test]
async fn new_staff_and_review(app: Application) -> laravel::Result<()> {
    let admin = User::factory().create().await?;
    let staff = User::factory().create().await?;
    let a = admin.id;
    let b = staff.id;
    db::query!("INSERT INTO organizations VALUES(2,'道院')")
        .insert()
        .await?;
    db::query!("INSERT INTO memberships VALUES(2,{a},'admin',1),(2,{b},'staff',1)")
        .insert()
        .await?;
    db::query!("INSERT INTO events(org,id,title,year,status,kind,source) VALUES(2,'past','前年総会',2025,'未定','通常',NULL),(2,'now','総会',2026,'未定','通常','past'),(2,'tpl','ひな形',2026,'未定','雛形',NULL)").insert().await?;
    db::query!("INSERT INTO tasks(org,event,id,title,leader,anchor,offset_days,state,steps,url) VALUES(2,'now','t','申請',{b},'開催日',0,'未着手','提出','https://drive.google.com/')").insert().await?;
    let s = json!({"org":2});
    app.get("/events/now")
        .acting_as(&staff)
        .with_session(s.clone())
        .await
        .assert_ok()
        .assert_see("前年総会")
        .assert_see("提出")
        .assert_see("drive.google.com");
    app.post("/events/now/tasks")
        .acting_as(&staff)
        .with_session(s.clone())
        .form([
            ("org", "2"),
            ("state", "完了"),
            ("task", "t"),
            ("checks[]", "0"),
        ])
        .await
        .assert_redirect();
    app.get("/events/now")
        .acting_as(&staff)
        .with_session(s.clone())
        .await
        .assert_ok()
        .assert_see("が更新");
    app.post("/events/now/reviews")
        .acting_as(&staff)
        .with_session(s.clone())
        .form([("org", "2"), ("body", "控えを保管")])
        .await
        .assert_redirect();
    let id = db::query!("SELECT id FROM reviews")
        .scalar::<String>()
        .await?
        .unwrap();
    for (user, code) in [(&staff, 403), (&admin, 302), (&admin, 409)] {
        app.post("/events/now/reviews")
            .acting_as(user)
            .with_session(s.clone())
            .form([
                ("org", "2"),
                ("review", id.as_str()),
                ("decision", "採用"),
                ("template", "tpl"),
            ])
            .await
            .assert_status(code);
    }
    assert_eq!(
        db::query!("SELECT count(*) FROM tasks WHERE event='tpl' AND steps='控えを保管'")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    assert_eq!(
        db::query!("SELECT checked FROM tasks WHERE event='now'")
            .scalar::<String>()
            .await?
            .as_deref(),
        Some("[0]")
    );
    Ok(())
}
