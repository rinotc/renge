use app::models::User;
use laravel::{db, testing::prelude::*};
use serde_json::json;
use uuid::Uuid;
#[laravel::test]
async fn rollover_and_adjustment(app: Application) -> laravel::Result<()> {
    let u = User::factory().create().await?;
    let staff = User::factory().create().await?;
    let uid = u.id;
    let worker = staff.id;
    db::query!("INSERT INTO organizations VALUES(5,'A'),(6,'B')")
        .insert()
        .await?;
    db::query!("INSERT INTO memberships VALUES(5,{uid},'admin',1),(5,{worker},'staff',1)")
        .insert()
        .await?;
    let session = json!({"org":5});
    db::query!(
        "INSERT INTO events(org,id,title,year) VALUES(5,'one','総会',2026),(5,'two','合宿',2026)"
    )
    .insert()
    .await?;
    app::testing::linked_field(5, "one", "status", "確定".into()).await?;
    app::testing::linked_field(5, "one", "day", "2026-04-21".into()).await?;
    app::testing::linked_field(5, "one", "owner", uid.to_string()).await?;
    db::query!("INSERT INTO participants(org,event,id,name,email) VALUES(5,'one','p','架空','u@example.test')").insert().await?;
    app.post("/roles")
        .acting_as(&u)
        .with_session(session.clone())
        .form([
            ("org", "5"),
            ("year", "2026"),
            ("role", "会計"),
            ("leader", &worker.to_string()),
        ])
        .await
        .assert_redirect();
    app.post("/events/one/tasks")
        .acting_as(&u)
        .with_session(session.clone())
        .form([
            ("org", "5"),
            ("title", "入金"),
            ("role", "会計"),
            ("anchor", "開催日"),
            ("days", "-7"),
        ])
        .await
        .assert_redirect();
    let id = db::query!("SELECT id FROM tasks WHERE leader={worker} AND due='2026-04-14'")
        .scalar::<String>()
        .await?
        .unwrap();
    app.post("/events/one/tasks")
        .acting_as(&staff)
        .with_session(session.clone())
        .form([("org", "5"), ("task", id.as_str()), ("state", "完了")])
        .await
        .assert_redirect();
    app.post("/events/one/tasks")
        .acting_as(&u)
        .with_session(session.clone())
        .form([
            ("org", "5"),
            ("title", "会場"),
            ("anchor", "外部締切"),
            ("days", "-1"),
        ])
        .await
        .assert_redirect();
    app.get("/tasks/all?year=2026")
        .acting_as(&u)
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_see("会場");
    app.get("/events/one/tasks")
        .acting_as(&u)
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_see("期限未確定");
    let nonce = Uuid::new_v4().to_string();
    let preview = app
        .post("/events/one/edit")
        .acting_as(&u)
        .with_session(session.clone())
        .form([
            ("org", "5"),
            ("nonce", nonce.as_str()),
            ("title", "総会"),
            ("fields", r#"[{"key":"day","kind":"date","label":"開催日","values":["2026-05-01"]},{"key":"external","kind":"date","label":"外部締切","values":["2026-04-26"]}]"#),
        ])
        .await;
    preview
        .assert_ok()
        .assert_see("保護")
        .assert_see("2026-04-25");
    app.post("/confirm")
        .acting_as(&u)
        .with_session(json!({"org":5,"preview":preview.session("preview")}))
        .form([("org", "5"), ("nonce", &nonce)])
        .await
        .assert_redirect();
    assert_eq!(
        db::query!("SELECT count(*) FROM tasks WHERE due IN ('2026-04-14','2026-04-25')")
            .scalar::<i64>()
            .await?,
        Some(2)
    );
    let nonce = Uuid::new_v4().to_string();
    let response = app
        .post("/copy")
        .acting_as(&u)
        .with_session(session.clone())
        .form([
            ("org", "5"),
            ("nonce", nonce.as_str()),
            ("ids[]", "one"),
            ("ids[]", "two"),
            ("months", "12"),
        ])
        .await;
    response
        .assert_ok()
        .assert_see("2027-04-25")
        .assert_see("未割当");
    let data = json!({"org":5,"preview":response.session("preview")});
    db::query!("UPDATE events SET title='変更' WHERE id='two'")
        .update()
        .await?;
    app.post("/confirm")
        .acting_as(&u)
        .with_session(data.clone())
        .form([("org", "5"), ("nonce", &nonce)])
        .await
        .assert_status(409);
    assert_eq!(
        db::query!("SELECT count(*) FROM events")
            .scalar::<i64>()
            .await?,
        Some(2)
    );
    db::query!("UPDATE events SET title='合宿' WHERE id='two'")
        .update()
        .await?;
    for code in [302, 409] {
        app.post("/confirm")
            .acting_as(&u)
            .with_session(data.clone())
            .form([("org", "5"), ("nonce", &nonce)])
            .await
            .assert_status(code);
    }
    assert_eq!(
        db::query!("SELECT count(*) FROM event_details WHERE year=2027 AND owner IS NULL")
            .scalar::<i64>()
            .await?,
        Some(2)
    );
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM tasks WHERE event!='one' AND leader IS NULL AND state='未着手'"
        )
        .scalar::<i64>()
        .await?,
        Some(2)
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM participants")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    Ok(())
}
