use app::models::User;
use laravel::{db, testing::prelude::*};
use serde_json::json;
#[laravel::test]
async fn explicit_grant_and_revocation(app: Application) -> laravel::Result<()> {
    let u = User::factory().create().await?;
    let uid = u.id;
    db::query!("INSERT INTO organizations VALUES(11,'A'),(22,'B'),(33,'C')")
        .insert()
        .await?;
    db::query!("INSERT INTO memberships VALUES(11,{uid},'admin',1),(22,{uid},'admin',1),(33,{uid},'admin',1)").insert().await?;
    db::query!("INSERT INTO events(org,id,title,year,kind) VALUES(11,'tpl','非公開名',2027,'雛形'),(11,'joint','合同の秘密名',2027,'通常')").insert().await?;
    app::testing::linked_field(11, "tpl", "note", "内部資料".into()).await?;
    app::testing::linked_field(11, "joint", "status", "確定".into()).await?;
    app::testing::linked_field(11, "joint", "day", "2027-07-11".into()).await?;
    app::testing::linked_field(11, "joint", "note", "担当者名".into()).await?;
    db::query!("INSERT INTO tasks(org,event,id,title,anchor,offset_days,state,url,steps) VALUES(11,'tpl','t','個人名','外部締切',-12,'完了','https://example.test/secret','手順書')").insert().await?;
    app.get("/shares")
        .acting_as(&u)
        .with_session(json!({"org":22}))
        .await
        .assert_ok()
        .assert_see("共有中の行事はありません");
    for event in ["tpl", "joint"] {
        app.post("/shares")
            .acting_as(&u)
            .with_session(json!({"org":22}))
            .form([("org", "22"), ("action", "invite")])
            .await
            .assert_redirect();
        let code = db::query!("SELECT code FROM invitations")
            .scalar::<String>()
            .await?
            .unwrap();
        app.post("/shares")
            .acting_as(&u)
            .with_session(json!({"org":11}))
            .form([
                ("org", "11"),
                ("action", "offer"),
                ("event", event),
                ("label", "合宿"),
                ("code", &code),
            ])
            .await
            .assert_redirect();
        let id = db::query!("SELECT id FROM shares WHERE event={event}")
            .scalar::<String>()
            .await?
            .unwrap();
        let a = json!({"org":11});
        let b = json!({"org":22});
        let c = json!({"org":33});
        app.get("/shares")
            .acting_as(&u)
            .with_session(b.clone())
            .await
            .assert_see("承認待ち")
            .assert_dont_see("2027-07-11")
            .assert_dont_see("外部締切");
        app.post("/shares")
            .acting_as(&u)
            .with_session(c.clone())
            .form([("org", "33"), ("action", "accept"), ("id", &id)])
            .await
            .assert_not_found();
        app.post("/shares")
            .acting_as(&u)
            .with_session(b.clone())
            .form([("org", "22"), ("action", "accept"), ("id", &id)])
            .await
            .assert_redirect();
        app.get("/shares")
            .acting_as(&u)
            .with_session(c)
            .await
            .assert_dont_see("合宿");
        let page = app
            .get("/shares")
            .acting_as(&u)
            .with_session(b.clone())
            .await;
        page.assert_ok().assert_see("合宿");
        for value in [
            "内部資料",
            "手順書",
            "個人名",
            "非公開名",
            "秘密名",
            "secret",
            "担当者名",
        ] {
            page.assert_dont_see(value);
        }
        if event == "tpl" {
            page.assert_see("外部締切");
            app.post("/shares")
                .acting_as(&u)
                .with_session(b.clone())
                .form([
                    ("org", "22"),
                    ("action", "import"),
                    ("id", &id),
                    ("year", "2028"),
                ])
                .await
                .assert_redirect();
            assert_eq!(db::query!("SELECT count(*) FROM tasks WHERE org=22 AND title='準備' AND steps IS NULL AND url IS NULL AND state='未着手'").scalar::<i64>().await?,Some(1));
        } else {
            page.assert_see("2027-07-11");
            app.post("/shares")
                .acting_as(&u)
                .with_session(b.clone())
                .form([
                    ("org", "22"),
                    ("action", "count"),
                    ("headcount", "16"),
                    ("id", &id),
                ])
                .await
                .assert_redirect();
            app.get("/shares")
                .acting_as(&u)
                .with_session(a.clone())
                .await
                .assert_see("16");
        }
        app.post("/shares")
            .acting_as(&u)
            .with_session(a)
            .form([("org", "11"), ("action", "revoke"), ("id", &id)])
            .await
            .assert_redirect();
        app.get("/shares")
            .acting_as(&u)
            .with_session(b.clone())
            .await
            .assert_dont_see("合宿");
        app.post("/shares")
            .acting_as(&u)
            .with_session(b)
            .form([
                ("org", "22"),
                ("action", "count"),
                ("headcount", "17"),
                ("id", &id),
            ])
            .await
            .assert_not_found();
    }
    Ok(())
}
