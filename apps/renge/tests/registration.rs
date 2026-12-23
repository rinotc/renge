use app::models::User;
use laravel::{db, http::client, testing::prelude::*};
use serde_json::json;
#[laravel::test]
async fn registration_and_payment_are_scoped(app: Application) -> laravel::Result<()> {
    let admin = User::factory().create().await?;
    let u = User::factory().create().await?;
    let a = admin.id;
    let b = u.id;
    let s = json!({"org":3});
    db::query!("INSERT INTO organizations VALUES(3,'道院')")
        .insert()
        .await?;
    db::query!("INSERT INTO memberships VALUES(3,{a},'admin',1),(3,{b},'viewer',1)")
        .insert()
        .await?;
    db::query!(
        "INSERT INTO events(org,id,title,year) VALUES(3,'new','合宿',2026),(3,'past','前年',2025)"
    )
    .insert()
    .await?;
    app::testing::linked_field(3, "new", "internal", "2100-01-01".into()).await?;
    app::testing::linked_field(3, "past", "internal", "2000-01-01".into()).await?;
    for (id, status) in [("new", 302), ("new", 302), ("past", 409)] {
        app.post(format!("/events/{id}/apply"))
            .acting_as(&u)
            .with_session(s.clone())
            .form([("org", "3"), ("attendance", "attending")])
            .await
            .assert_status(status);
    }
    app.post("/events/new/participants")
        .acting_as(&admin)
        .with_session(s.clone())
        .form([
            ("org", "3"),
            ("action", "add"),
            ("name", "重複"),
            ("email", u.email.as_str()),
        ])
        .await
        .assert_status(409);
    assert_eq!(
        db::query!("SELECT count(*) FROM participants")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    db::query!("INSERT INTO participants(org,event,id,name,email) VALUES(3,'new','p','架空','fake@example.test')").insert().await?;
    for (actor, code) in [(&u, 403), (&admin, 302)] {
        app.post("/events/new/participants")
            .acting_as(actor)
            .with_session(s.clone())
            .form([
                ("org", "3"),
                ("action", "payment"),
                ("person", "p"),
                ("paid", "1"),
            ])
            .await
            .assert_status(code);
    }
    db::query!("INSERT INTO participants(org,event,id,name,email) VALUES(3,'past','late','架空','late@example.test')").insert().await?;
    app.post("/events/past/participants")
        .acting_as(&admin)
        .with_session(s.clone())
        .form([("org", "3"), ("action", "remind")])
        .await
        .assert_status(409);
    assert_eq!(
        db::query!("SELECT count(*) FROM reminders")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    let fake = client::fake();
    for _ in 0..2 {
        app.post("/events/new/participants")
            .acting_as(&admin)
            .with_session(s.clone())
            .form([("org", "3"), ("action", "remind")])
            .await
            .assert_redirect();
    }
    fake.assert_sent_count(0);
    assert_eq!(
        db::query!("SELECT count(*) FROM reminders WHERE person='p' AND recipient='test-only'")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    assert_eq!(
        db::query!("SELECT paid FROM participants WHERE id='p'")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    app.get("/events/new")
        .acting_as(&u)
        .with_session(s.clone())
        .await
        .assert_ok()
        .assert_dont_see("fake@example.test");
    app.get("/events/new")
        .acting_as(&admin)
        .with_session(s)
        .await
        .assert_ok()
        .assert_see("入金済");
    app::line::push("fake", "test-only", "確認", uuid::Uuid::new_v4()).await?;
    fake.assert_sent_count(1);
    fake.assert_sent(|r| {
        r.url() == "https://api.line.me/v2/bot/message/push"
            && r.data()["to"] == "test-only"
            && r.header("X-Line-Retry-Key").is_some()
    });
    Ok(())
}
