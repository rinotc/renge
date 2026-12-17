use app::models::User;
use laravel::{db, testing::prelude::*};
use serde_json::json;
#[laravel::test]
async fn membership_is_checked_on_every_request(app: Application) -> laravel::Result<()> {
    let dual = User::factory().create().await?;
    let view = User::factory().create().await?;
    let none = User::factory().create().await?;
    let u = dual.id;
    let v = view.id;
    db::query!("INSERT INTO organizations VALUES(10,'道院A'),(20,'道院B')")
        .insert()
        .await?;
    db::query!(
        "INSERT INTO memberships VALUES(10,{u},'admin',1),(20,{u},'admin',1),(10,{v},'viewer',1)"
    )
    .insert()
    .await?;
    db::query!("INSERT INTO events(org,id,title,year,status) VALUES(10,'a','大会',2026,'未定'),(10,'c','別行事',2026,'未定'),(20,'b','機密',2026,'未定')").insert().await?;
    db::query!("INSERT INTO participants(org,event,id,name,email) VALUES(10,'a','p','個人','secret@example.test')").insert().await?;
    let a = json!({"org":10});
    let b = json!({"org":20});
    app.get("/members")
        .acting_as(&dual)
        .with_session(a.clone())
        .await
        .assert_ok()
        .assert_see("所属と権限");
    app.get("/auth/google").await.assert_not_found();
    app.get("/")
        .acting_as(&dual)
        .with_session(a.clone())
        .await
        .assert_ok()
        .assert_dont_see("機密");
    app.get("/events/b")
        .acting_as(&dual)
        .with_session(a.clone())
        .header("hx-request", "true")
        .await
        .assert_not_found();
    app.get("/events/a")
        .acting_as(&view)
        .with_session(a.clone())
        .await
        .assert_ok()
        .assert_dont_see("secret@example.test");
    app.get("/members")
        .acting_as(&view)
        .with_session(a.clone())
        .await
        .assert_forbidden();
    app.post("/groups")
        .acting_as(&none)
        .form([("org", "10")])
        .await
        .assert_forbidden();
    app.post("/groups")
        .acting_as(&view)
        .form([("org", "20")])
        .await
        .assert_forbidden();
    app.post("/events/a/delete")
        .acting_as(&dual)
        .with_session(b)
        .form([("org", "10")])
        .await
        .assert_forbidden();
    app.post("/events/a/delete")
        .acting_as(&view)
        .with_session(a.clone())
        .form([("org", "10")])
        .await
        .assert_forbidden();
    app.post("/events/c/participants")
        .acting_as(&dual)
        .with_session(a.clone())
        .form([("org", "10"), ("action", "delete"), ("person", "p")])
        .await
        .assert_not_found();
    assert!(
        db::query!(
            "INSERT INTO participants(org,event,id,name,email) VALUES(20,'a','mix','X','x')"
        )
        .insert()
        .await
        .is_err()
    );
    app.post("/members")
        .acting_as(&dual)
        .with_session(a.clone())
        .form([
            ("org", "10"),
            ("email", dual.email.as_str()),
            ("role", "viewer"),
            ("active", "0"),
        ])
        .await
        .assert_status(409);
    assert_eq!(
        db::query!("SELECT count(*) FROM events")
            .scalar::<i64>()
            .await?,
        Some(3)
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM participants")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    for (role, active) in [("staff", "1"), ("viewer", "1"), ("viewer", "0")] {
        app.post("/members")
            .acting_as(&dual)
            .with_session(a.clone())
            .form([
                ("org", "10"),
                ("email", view.email.as_str()),
                ("role", role),
                ("active", active),
            ])
            .await
            .assert_redirect();
        app.get("/events/a")
            .acting_as(&view)
            .with_session(a.clone())
            .await
            .assert_status(if active == "1" { 200 } else { 403 });
        if role == "viewer" {
            app.post("/events")
                .acting_as(&view)
                .with_session(a.clone())
                .form([
                    ("org", "10"),
                    ("title", "不正"),
                    ("starts_at", "2026-09-01T12:00"),
                ])
                .await
                .assert_forbidden();
        }
    }
    assert_eq!(
        db::query!("SELECT count(*) FROM events")
            .scalar::<i64>()
            .await?,
        Some(3)
    );
    Ok(())
}
