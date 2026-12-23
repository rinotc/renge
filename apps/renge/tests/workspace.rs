use app::models::User;
use laravel::{db, testing::prelude::*};
use serde_json::json;

#[laravel::test]
async fn personal_and_annual_views(app: Application) -> laravel::Result<()> {
    let admin = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let a = admin.id;
    let b = viewer.id;
    let s = json!({"org":1});
    db::query!("INSERT INTO organizations VALUES(1,'東'),(2,'西')")
        .insert()
        .await?;
    db::query!("INSERT INTO memberships VALUES(1,{a},'admin',1),(1,{b},'viewer',1)")
        .insert()
        .await?;
    db::query!("INSERT INTO events(org,id,title,kind,year) VALUES(1,'open','合宿','通常',2100),(1,'none','講習会','通常',2100),(1,'done','総会','通常',2100),(1,'past','過去','通常',2100),(1,'cancel','中止行事','通常',2100),(1,'tpl','雛形行事','雛形',2100),(2,'other','他団体','通常',2100)").insert().await?;
    app::testing::linked_field(1, "open", "status", "確定".into()).await?;
    app::testing::linked_field(1, "open", "day", "2100-05-01".into()).await?;
    app::testing::linked_field(1, "none", "status", "確定".into()).await?;
    app::testing::linked_field(1, "none", "day", "2100-05-02".into()).await?;
    app::testing::linked_field(1, "done", "status", "確定".into()).await?;
    app::testing::linked_field(1, "done", "day", "2100-05-03".into()).await?;
    app::testing::linked_field(1, "past", "status", "確定".into()).await?;
    app::testing::linked_field(1, "past", "day", "2000-05-01".into()).await?;
    app::testing::linked_field(1, "cancel", "status", "中止".into()).await?;
    db::query!(
        "INSERT INTO tasks(org,event,id,title,leader,assistant,anchor,offset_days,state,due) VALUES
        (1,'open','t1','準備する',{a},{a},'開催日',0,'未着手','2000-01-01'),
        (1,'open','t2','弁当の確認',NULL,{a},'開催日',0,'未着手','2000-01-02'),
        (1,'done','t3','終了済',{a},NULL,'開催日',0,'完了',NULL)"
    )
    .insert()
    .await?;
    let home = app
        .get("/?year=2100&q=invalid")
        .acting_as(&admin)
        .with_session(s.clone())
        .await;
    assert_eq!(home.text().matches("準備する").count(), 1);
    home.assert_ok()
        .assert_see_in_order(&[
            "主担当",
            "準備する",
            "副担当",
            "弁当の確認",
            "合宿 の出欠を回答",
        ])
        .assert_dont_see("終了済")
        .assert_dont_see("過去")
        .assert_dont_see("中止行事")
        .assert_dont_see("雛形行事")
        .assert_dont_see("他団体")
        .assert_see_html("/events/open/tasks#tt1")
        .assert_see_html("/events/open#apply");
    app.get("/operations?year=2100&q=invalid")
        .acting_as(&admin)
        .with_session(s.clone())
        .await
        .assert_ok()
        .assert_see("完了 0 / 2")
        .assert_see("タスク未登録")
        .assert_see("全件完了")
        .assert_see_in_order(&["期限超過", "未割当", "弁当の確認"]);
    app.get("/events?year=2100&q=%E5%90%88%E5%AE%BF")
        .acting_as(&admin)
        .with_session(s.clone())
        .await
        .assert_ok()
        .assert_see("合宿")
        .assert_dont_see("講習会")
        .assert_see("進捗　0 / 2");
    app.get("/events/open/tasks?q=A%26B&status=")
        .acting_as(&admin)
        .with_session(s.clone())
        .await
        .assert_ok()
        .assert_see_html("year=2100&amp;q=A%26B");
    app.get("/organization/rollover?year=2100&q=invalid")
        .acting_as(&admin)
        .with_session(s.clone())
        .await
        .assert_ok()
        .assert_see("合宿")
        .assert_see("講習会");
    for path in [
        "/planning/create",
        "/organization",
        "/organization/roles",
        "/organization/rollover",
        "/organization/templates",
        "/tasks/all",
        "/operations",
        "/events/open/settings",
        "/events/open/participants",
        "/events/open/payments",
        "/events/open/reviews",
    ] {
        app.get(path)
            .acting_as(&admin)
            .with_session(s.clone())
            .await
            .assert_ok();
        app.get(path)
            .acting_as(&viewer)
            .with_session(s.clone())
            .await
            .assert_forbidden();
    }
    for path in ["/tasks", "/events", "/events/open", "/events/open/tasks"] {
        app.get(path)
            .acting_as(&viewer)
            .with_session(s.clone())
            .await
            .assert_ok()
            .assert_dont_see("入金管理");
    }
    app.get("/events/other/payments")
        .acting_as(&admin)
        .with_session(s.clone())
        .await
        .assert_not_found();
    for id in ["open", "none", "done"] {
        app.post(format!("/events/{id}/apply"))
            .acting_as(&viewer)
            .with_session(s.clone())
            .form([("org", "1"), ("attendance", "attending")])
            .await
            .assert_redirect();
    }
    app.get("/?year=2100")
        .acting_as(&viewer)
        .with_session(s)
        .await
        .assert_ok()
        .assert_see("未完了の担当作業や回答が必要な行事はありません")
        .assert_see("参加予定")
        .assert_dont_see("の出欠を回答");
    Ok(())
}

#[laravel::test]
async fn collection_tracks_only_attendees(app: Application) -> laravel::Result<()> {
    let admin = User::factory().create().await?;
    let a = admin.id;
    let s = json!({"org":1});
    db::query!("INSERT INTO organizations VALUES(1,'東')")
        .insert()
        .await?;
    db::query!("INSERT INTO memberships VALUES(1,{a},'admin',1)")
        .insert()
        .await?;
    db::query!("INSERT INTO events(org,id,title,year) VALUES(1,'e','大会',2100)")
        .insert()
        .await?;

    let url = "/events/e/payments";
    app.get(url)
        .acting_as(&admin)
        .with_session(s.clone())
        .await
        .assert_ok()
        .assert_see("参加予定者はいません")
        .assert_dont_see("集金完了");
    db::query!(
        "INSERT INTO participants(org,event,id,name,email,attendance,paid) VALUES
        (1,'e','a','完納者','a@example.test','attending',1),
        (1,'e','b','未納者','b@example.test','attending',0),
        (1,'e','c','欠席者','c@example.test','declined',0),
        (1,'e','d','保留者','d@example.test','pending',0)"
    )
    .insert()
    .await?;
    app.get(url)
        .acting_as(&admin)
        .with_session(s.clone())
        .await
        .assert_ok()
        .assert_see("入金済 1 / 2")
        .assert_see("未納者")
        .assert_dont_see("完納者")
        .assert_dont_see("欠席者")
        .assert_dont_see("保留者");
    app.get("/events/e/participants?list=pending")
        .acting_as(&admin)
        .with_session(s.clone())
        .await
        .assert_ok()
        .assert_see("保留者")
        .assert_dont_see("完納者");
    for (paid, list, expected) in [("1", "", "集金完了"), ("0", "all", "完納者")] {
        app.post("/events/e/participants")
            .acting_as(&admin)
            .with_session(s.clone())
            .header("hx-request", "true")
            .form([
                ("org", "1"),
                ("person", "b"),
                ("action", "payment"),
                ("paid", paid),
                ("list", list),
            ])
            .await
            .assert_ok()
            .assert_see(expected);
    }
    app.get(url)
        .acting_as(&admin)
        .with_session(s)
        .await
        .assert_see("未納者");
    Ok(())
}
