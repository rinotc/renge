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
