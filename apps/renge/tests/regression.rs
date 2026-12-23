use app::models::User;
use laravel::{db, testing::prelude::*};
use serde_json::json;
#[laravel::test]
async fn event_and_attendance(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let uid = user.id;
    db::query!("INSERT INTO organizations(name) VALUES('東道院')")
        .insert()
        .await?;
    let org = db::query!("SELECT id FROM organizations")
        .scalar::<i64>()
        .await?
        .unwrap();
    db::query!("INSERT INTO memberships(org,uid,role) VALUES({org},{uid},'admin')")
        .insert()
        .await?;
    let session = json!({"org":org});
    let num = org.to_string();
    app.get("/groups")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("東道院");
    app.post("/groups")
        .acting_as(&user)
        .form([("org", &num)])
        .await
        .assert_redirect()
        .assert_session_has("org", org);
    app.get("/")
        .acting_as(&user)
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_header_present("x-request-id");
    app.post("/events")
        .acting_as(&user)
        .with_session(session.clone())
        .header("hx-request", "true")
        .form([
            ("org", num.as_str()),
            ("title", "総会"),
            ("fields", r#"[{"key":"day","kind":"date","label":"開催日","values":["2026-04-01"]},{"key":"time","kind":"time","label":"開始時刻","values":["09:00"]}]"#),
        ])
        .await
        .assert_ok()
        .assert_see("総会");
    let id = db::query!("SELECT id FROM events WHERE org={org}")
        .scalar::<String>()
        .await?
        .unwrap();
    let url = format!("/events/{id}");
    let people = format!("{url}/participants");
    app.get(&url)
        .acting_as(&user)
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_see("参加者");
    for (email, code) in [("invalid", 400), ("a@example.test", 200)] {
        app.post(&people)
            .acting_as(&user)
            .with_session(session.clone())
            .header("hx-request", "true")
            .form([
                ("org", num.as_str()),
                ("action", "add"),
                ("name", "架空"),
                ("email", email),
            ])
            .await
            .assert_status(code);
    }
    let p = db::query!("SELECT id FROM participants WHERE org={org}")
        .scalar::<String>()
        .await?
        .unwrap();
    for action in ["attendance", "delete"] {
        app.post(&people)
            .acting_as(&user)
            .with_session(session.clone())
            .header("hx-request", "true")
            .form([
                ("org", num.as_str()),
                ("action", action),
                ("person", &p),
                ("attendance", "attending"),
            ])
            .await
            .assert_ok();
        let state = db::query!("SELECT attendance FROM participants WHERE org={org}")
            .scalar::<String>()
            .await?;
        assert_eq!(
            state.as_deref(),
            (action == "attendance").then_some("attending")
        );
    }
    app.post(format!("{url}/delete"))
        .acting_as(&user)
        .with_session(session)
        .form([("org", &num)])
        .await
        .assert_redirect();
    assert_eq!(
        db::query!("SELECT count(*) FROM events")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    Ok(())
}
