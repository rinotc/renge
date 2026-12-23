use adapters_sqlite::events;
use app::models::User;
use laravel::{db, testing::prelude::*};
use serde_json::json;

#[laravel::test]
async fn event_templates_are_scoped_and_copied(app: Application) -> laravel::Result<()> {
    let admin = User::factory().create().await?;
    let uid = admin.id;
    let staff = User::factory().create().await?;
    let worker = staff.id;
    db::query!("INSERT INTO organizations VALUES(1,'A'),(2,'B')")
        .insert()
        .await?;
    db::query!("INSERT INTO memberships VALUES(1,{uid},'admin',1),(2,{uid},'admin',1),(1,{worker},'staff',1)").insert().await?;
    let s = json!({"org":1});
    let path = "/organization/templates";
    let schema = r#"[{"kind":"multi","label":"持ち物","options":["帽子","水筒"]}]"#;
    let create = [
        ("org", "1"),
        ("year", "2027"),
        ("action", "save"),
        ("name", "遠足"),
        ("fields", schema),
    ];
    app.post(path)
        .acting_as(&staff)
        .with_session(s.clone())
        .form(create)
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&admin)
        .with_session(s.clone())
        .form(create)
        .await
        .assert_redirect();
    let id = events::templates(1).await?.remove(0).id;
    for url in [path, "/planning/create"] {
        let response = app.get(url).acting_as(&admin).with_session(s.clone()).await;
        response
            .assert_ok()
            .assert_see("遠足")
            .assert_see("行事名のみ");
    }
    app.get("/planning/create")
        .acting_as(&admin)
        .with_session(json!({"org":2}))
        .await
        .assert_ok()
        .assert_dont_see("遠足");
    let fields = json!([
        {"kind":"user","label":"案内係","values":[worker.to_string()]},
        {"kind":"text","label":"集合場所","values":["正門"]},
        {"kind":"multiline_text","label":"案内","values":["一行目\n二行目"]},
        {"kind":"date","label":"下見","values":["2028-02-29"]},
        {"kind":"time","label":"集合","values":["08:30"]},
        {"kind":"single","label":"交通","options":["徒歩","バス"],"values":["バス"]},
        {"kind":"multi","label":"持ち物","options":["帽子","水筒"],"values":["帽子","水筒"]}
    ])
    .to_string();
    app.post("/events")
        .acting_as(&admin)
        .with_session(json!({"org":2}))
        .form([("org", "2"), ("title", "春"), ("fields", &fields)])
        .await
        .assert_forbidden();
    app.post("/events")
        .acting_as(&admin)
        .with_session(s.clone())
        .form([
            ("org", "1"),
            ("year", "2027"),
            ("title", "春"),
            ("fields", &fields),
        ])
        .await
        .assert_redirect();
    let event = events::search(1, 2027, "", "").await?.remove(0);
    assert!(event.owner.is_none() && event.day.is_none());
    let event_id = &event.id;
    assert_eq!(
        db::query!("SELECT count(*) FROM event_fields WHERE org=1 AND event={event_id}")
            .scalar::<i64>()
            .await?,
        Some(7)
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM event_field_values WHERE org=1 AND event={event_id}")
            .scalar::<i64>()
            .await?,
        Some(8)
    );
    assert_eq!(
        db::query!(
            "SELECT uid FROM event_field_user_values WHERE org=1 AND event={event_id} AND field=0"
        )
        .scalar::<u64>()
        .await?,
        Some(worker)
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM event_field_options WHERE org=1 AND event={event_id}")
            .scalar::<i64>()
            .await?,
        Some(4)
    );
    assert!(db::query!("INSERT INTO event_field_multi_values(org,event,field,position,option_position) VALUES(1,{event_id},6,2,99)").insert().await.is_err());
    assert!(db::query!("INSERT INTO event_field_text_values(org,event,field,value) VALUES(1,{event_id},0,'wrong type')").insert().await.is_err());
    assert!(db::query!("INSERT INTO event_field_single_values(org,event,field,option_position) VALUES(1,{event_id},5,0)").insert().await.is_err());
    assert!(db::query!("INSERT INTO event_field_multi_values(org,event,field,position,option_position) VALUES(1,{event_id},6,2,0)").insert().await.is_err());
    assert!(db::query!("UPDATE event_field_date_values SET value='2027-02-29' WHERE org=1 AND event={event_id} AND field=3").update().await.is_err());
    assert!(db::query!("UPDATE event_field_time_values SET value='24:00' WHERE org=1 AND event={event_id} AND field=4").update().await.is_err());
    let copy = domains_event::schedule::roll(&event, 12);
    assert!(copy.fields[0].values.is_empty());
    assert_eq!(copy.fields[3].values, ["2029-02-28"]);
    let update = [
        ("org", "1"),
        ("year", "2027"),
        ("action", "save"),
        ("id", id.as_str()),
        ("name", "秋"),
        ("fields", "[]"),
    ];
    app.post(path)
        .acting_as(&admin)
        .with_session(s.clone())
        .form(update)
        .await
        .assert_redirect();
    assert_eq!(events::templates(1).await?[0].name, "秋");
    for (org, code) in [("2", 404), ("1", 302)] {
        app.post(path)
            .acting_as(&admin)
            .with_session(json!({"org":org.parse::<i64>().unwrap()}))
            .form([
                ("org", org),
                ("year", "2027"),
                ("action", "delete"),
                ("id", &id),
            ])
            .await
            .assert_status(code);
    }
    assert!(events::templates(1).await?.is_empty());
    let url = format!("/events/{}", event.id);
    app.get(&url)
        .acting_as(&admin)
        .with_session(s.clone())
        .await
        .assert_ok()
        .assert_see("帽子、水筒")
        .assert_see(&staff.name)
        .assert_see("二行目");
    let response = app
        .get(format!("{url}/settings"))
        .acting_as(&admin)
        .with_session(s.clone())
        .await;
    response.assert_ok().assert_see("持ち物");
    app.post("/events")
        .acting_as(&admin)
        .with_session(s)
        .form([("org", "1"), ("title", "名のみ"), ("fields", "[]")])
        .await
        .assert_redirect();
    events::delete(1, event_id).await?;
    assert_eq!(
        db::query!("SELECT count(*) FROM event_fields WHERE org=1 AND event={event_id}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM event_field_values WHERE org=1 AND event={event_id}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM event_field_options WHERE org=1 AND event={event_id}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    Ok(())
}
