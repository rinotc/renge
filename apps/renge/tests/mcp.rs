use app::models::User;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use laravel::{db, testing::prelude::*};
use serde_json::json;
use sha2::{Digest, Sha256};
#[laravel::test]
async fn consent_exchange_and_revoke(app: Application) -> laravel::Result<()> {
    let u = User::factory().create().await?;
    let uid = u.id;
    db::query!("INSERT INTO organizations VALUES(5,'A')")
        .insert()
        .await?;
    db::query!("INSERT INTO memberships VALUES(5,{uid},'admin',1)")
        .insert()
        .await?;
    let session = json!({"org":5});
    app.get("/connections")
        .acting_as(&u)
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_see("無効");
    let uri = "https://client.test/callback";
    let client = format!("{:x}", Sha256::digest(uri));
    let verifier = "a".repeat(43);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
    let path = format!(
        "/oauth/authorize?client_id={client}&redirect_uri={uri}&response_type=code&state=test&resource=https://renge.test/mcp&code_challenge_method=S256&code_challenge={challenge}"
    );
    app.get(&path).acting_as(&u).await.assert_forbidden();
    app.post("/connections")
        .acting_as(&u)
        .with_session(session.clone())
        .form([("org", "5"), ("action", "enable")])
        .await
        .assert_redirect();
    let r = app.get(&path).acting_as(&u).await;
    r.assert_ok();
    let pending = r.session("mcp_request").unwrap();
    let nonce = pending[0].as_str().unwrap();
    let r = app
        .post("/oauth/authorize")
        .acting_as(&u)
        .with_session(json!({"mcp_request":pending}))
        .form([("org", "5"), ("nonce", nonce), ("scope", "read")])
        .await;
    r.assert_redirect();
    let url = url::Url::parse(r.header("location").unwrap()).unwrap();
    let code = url.query_pairs().find(|x| x.0 == "code").unwrap().1;
    for (key, status) in [
        ("b".repeat(43), 400),
        (verifier.clone(), 200),
        (verifier, 400),
    ] {
        app.post("/oauth/token")
            .form([
                ("grant_type", "authorization_code"),
                ("client_id", &client),
                ("redirect_uri", uri),
                ("resource", "https://renge.test/mcp"),
                ("code", &code),
                ("code_verifier", &key),
            ])
            .await
            .assert_status(status);
    }
    app.post("/connections")
        .acting_as(&u)
        .with_session(session)
        .form([("org", "5"), ("action", "disable")])
        .await
        .assert_redirect();
    assert_eq!(
        db::query!("SELECT COUNT(*) FROM mcp_grants")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    Ok(())
}

#[laravel::test]
async fn system_role_never_enables_mcp(app: Application) -> laravel::Result<()> {
    let u = User::factory().create().await?;
    let uid = u.id;
    db::query!("INSERT INTO organizations VALUES(5,'A')")
        .insert()
        .await?;
    db::query!("INSERT INTO system_admins(uid) VALUES({uid})")
        .insert()
        .await?;
    for member in [false, true] {
        if member {
            db::query!("INSERT INTO memberships VALUES(5,{uid},'viewer',1)")
                .insert()
                .await?;
        }
        app.post("/connections")
            .acting_as(&u)
            .with_session(json!({"org":5}))
            .form([("org", "5"), ("action", "enable")])
            .await
            .assert_forbidden();
    }
    app.post("/oauth/register")
        .json(json!({"redirect_uris":["https://client.test/callback"]}))
        .await
        .assert_status(201);
    app.post("/oauth/register")
        .json(json!({"redirect_uris":["https://client.test/callback/other"]}))
        .await
        .assert_status(400);
    Ok(())
}

async fn fixture() -> laravel::Result<User> {
    let u = User::factory().create().await?;
    let uid = u.id;
    let hash = format!("{:x}", Sha256::digest("fixture"));
    db::query!("INSERT INTO organizations VALUES(5,'A'),(6,'他団体')")
        .insert()
        .await?;
    db::query!("INSERT INTO memberships VALUES(5,{uid},'admin',1)")
        .insert()
        .await?;
    db::query!("INSERT INTO system_admins(uid) VALUES({uid})")
        .insert()
        .await?;
    db::query!(
        "INSERT INTO events(org,id,title,year) VALUES(5,'a','総会',2026),(6,'b','他団体',2026)"
    )
    .insert()
    .await?;
    db::query!("INSERT INTO participants(org,event,id,name,email) VALUES(5,'a','p','個人','p@example.test')").insert().await?;
    db::query!("INSERT INTO mcp_enabled VALUES(5)")
        .insert()
        .await?;
    db::query!("INSERT INTO mcp_grants VALUES('g',5,{uid},0,'https://renge.test','test','https://client.test/callback','read','',NULL,{hash},unixepoch()+3600)").insert().await?;
    Ok(u)
}
async fn rpc(app: &Application, method: &str, params: serde_json::Value) -> serde_json::Value {
    let response = app
        .post("/mcp")
        .header("Authorization", "Bearer fixture")
        .json(json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}))
        .await;
    response.assert_ok();
    response.json()
}
#[laravel::test]
async fn tools_are_tenant_scoped(app: Application) -> laravel::Result<()> {
    let u = fixture().await?;
    app.post("/mcp").json(json!({})).await.assert_status(401);
    app.post("/mcp")
        .header("Origin", "https://other.test")
        .json(json!({}))
        .await
        .assert_forbidden();
    app.get("/system")
        .header("Authorization", "Bearer fixture")
        .await
        .assert_redirect();
    let init = rpc(&app, "initialize", json!({"protocolVersion":"2025-06-18"})).await;
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    let tools = rpc(&app, "tools/list", json!({})).await;
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 9);
    for tool in tools["result"]["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        let args = if tool["inputSchema"]["required"].is_array() {
            json!({"event":"a"})
        } else {
            json!({})
        };
        let res = rpc(&app, "tools/call", json!({"name":name,"arguments":args})).await;
        assert!(res["result"]["isError"].is_null(), "{name}: {res}");
        let text = res["result"]["content"][0]["text"].as_str().unwrap();
        assert!(!text.contains("他団体") && !text.contains("個人") && !text.contains("p@example"));
        if name == "search_events" {
            assert!(text.contains("総会"));
        }
    }
    for name in ["system", "get_system_users", "get_event"] {
        let res = rpc(
            &app,
            "tools/call",
            json!({"name":name,"arguments":{"event":"b"}}),
        )
        .await;
        assert!(res["error"].is_object() || res["result"]["isError"] == true);
    }
    let uid = u.id;
    let second = User::factory().create().await?.id;
    db::query!("INSERT INTO memberships VALUES(5,{second},'admin',1)")
        .insert()
        .await?;
    db::query!("UPDATE memberships SET active=0 WHERE uid={uid}")
        .update()
        .await?;
    app.post("/mcp")
        .header("Authorization", "Bearer fixture")
        .json(json!({}))
        .await
        .assert_status(401);
    Ok(())
}

async fn propose(app: &Application, name: &str, args: serde_json::Value) -> String {
    let res = rpc(app, "tools/call", json!({"name":name,"arguments":args})).await;
    let data: serde_json::Value =
        serde_json::from_str(res["result"]["content"][0]["text"].as_str().unwrap())
            .expect("preview result");
    data["review_url"]
        .as_str()
        .unwrap()
        .strip_prefix("https://renge.test")
        .unwrap()
        .to_string()
}
async fn approve(app: &Application, u: &User, path: &str, expected: &str, status: u16) {
    let r = app
        .get(path)
        .acting_as(u)
        .with_session(json!({"org":5}))
        .await;
    r.assert_ok().assert_see(expected);
    let session = r.session("mcp_review").unwrap();
    for code in [status, 409] {
        app.post(path)
            .acting_as(u)
            .with_session(json!({"org":5,"mcp_review":session}))
            .form([("org", "5"), ("nonce", session[1].as_str().unwrap())])
            .await
            .assert_status(code);
    }
}
async fn allow() -> laravel::Result<()> {
    db::query!("UPDATE mcp_grants SET scope='read propose'")
        .update()
        .await?;
    Ok(())
}
#[laravel::test]
async fn approval_and_conflicts(app: Application) -> laravel::Result<()> {
    let u = fixture().await?;
    let args = json!({"event":"a","title":"総会改訂","day":"2026-09-10"});
    let denied = rpc(
        &app,
        "tools/call",
        json!({"name":"preview_event","arguments":args}),
    )
    .await;
    assert!(denied["error"].is_object());
    allow().await?;
    let path = propose(&app, "preview_event", args.clone()).await;
    app.post(&path)
        .acting_as(&u)
        .with_session(json!({"org":5}))
        .form([("org", "5"), ("nonce", "fake")])
        .await
        .assert_status(409);
    assert_eq!(
        adapters_sqlite::events::find(5, "a").await?.unwrap().title,
        "総会"
    );
    db::query!("UPDATE events SET title='他の更新' WHERE org=5")
        .update()
        .await?;
    approve(&app, &u, &path, "総会改訂", 409).await;
    let path = propose(&app, "preview_event", args).await;
    approve(&app, &u, &path, "総会改訂", 302).await;
    assert_eq!(
        adapters_sqlite::events::find(5, "a").await?.unwrap().title,
        "総会改訂"
    );
    let path = propose(
        &app,
        "preview_task",
        json!({"event":"a","title":"受付準備","leader":u.name}),
    )
    .await;
    approve(&app, &u, &path, "受付準備", 302).await;
    let task = adapters_sqlite::tasks::list(5, "a").await?.remove(0);
    assert_eq!(task.leader, Some(u.id));
    let path = propose(
        &app,
        "preview_progress",
        json!({"event":"a","task":task.id,"state":"完了"}),
    )
    .await;
    approve(&app, &u, &path, "完了", 302).await;
    let path = propose(
        &app,
        "preview_transfer",
        json!({"events":["a"],"months":12}),
    )
    .await;
    approve(&app, &u, &path, "行事を複製", 302).await;
    let path = propose(
        &app,
        "preview_event",
        json!({"title":"新規総会","day":"2027-04-01"}),
    )
    .await;
    approve(&app, &u, &path, "新規総会", 302).await;
    assert_eq!(
        db::query!("SELECT count(*) FROM mcp_history WHERE result='承認'")
            .scalar::<i64>()
            .await?,
        Some(5)
    );
    Ok(())
}

#[laravel::test]
async fn review_requires_live_grant_and_same_user(app: Application) -> laravel::Result<()> {
    let u = fixture().await?;
    let other = User::factory().create().await?;
    let uid = other.id;
    db::query!("INSERT INTO memberships VALUES(5,{uid},'admin',1)")
        .insert()
        .await?;
    allow().await?;
    let path = propose(&app, "preview_event", json!({"event":"a","note":"確認"})).await;
    app.get(&path)
        .acting_as(&other)
        .with_session(json!({"org":5}))
        .await
        .assert_status(409);
    let r = app
        .get(&path)
        .acting_as(&u)
        .with_session(json!({"org":5}))
        .await;
    r.assert_ok().assert_see("確認");
    let session = r.session("mcp_review").unwrap();
    db::query!("DELETE FROM mcp_grants").delete().await?;
    app.post(&path)
        .acting_as(&u)
        .with_session(json!({"org":5,"mcp_review":session}))
        .form([("org", "5"), ("nonce", session[1].as_str().unwrap())])
        .await
        .assert_status(409);
    assert!(
        adapters_sqlite::events::find(5, "a")
            .await?
            .unwrap()
            .note
            .is_none()
    );
    Ok(())
}

#[laravel::test]
async fn import_is_atomic(app: Application) -> laravel::Result<()> {
    let u = fixture().await?;
    allow().await?;
    let item = json!({"title":"春の会","day":"2027-04-01","tasks":[{"title":"会場予約","due":"2027-03-01"}]});
    for items in [
        json!([item, item]),
        json!([{"title":"仮","day":"来春"}]),
        json!([{"title":"仮","day":"2027-04-05","confirm":true}]),
    ] {
        let r = rpc(
            &app,
            "tools/call",
            json!({"name":"preview_import","arguments":{"items":items}}),
        )
        .await;
        assert!(r.to_string().contains("error"));
    }
    assert_eq!(
        db::query!("SELECT count(*) FROM mcp_proposals")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    let path = propose(
        &app,
        "preview_import",
        json!({"items":[item,{"title":"秋の会","day":"2027-10-01"}]}),
    )
    .await;
    let other = propose(
        &app,
        "preview_import",
        json!({"items":[{"title":"夏の会","day":"2027-07-01"},item]}),
    )
    .await;
    approve(&app, &u, &path, "会場予約", 302).await;
    approve(&app, &u, &other, "夏の会", 409).await;
    assert_eq!(
        db::query!("SELECT count(*) FROM events WHERE org=5")
            .scalar::<i64>()
            .await?,
        Some(3)
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM tasks WHERE org=5")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    Ok(())
}
