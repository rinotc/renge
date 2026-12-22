use adapters_sqlite::{access, accounts};
use app::models::User;
use laravel::{
    auth::social::{self, Provider},
    db,
    testing::prelude::*,
};
use serde_json::json;
use totp_rs::{Algorithm, Secret, TOTP};

fn google_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("GOOGLE_CLIENT_ID", "test-client"),
            ("GOOGLE_CLIENT_SECRET", "test-secret"),
            ("APP_KEY", "12345678901234567890123456789012"),
        ])
        .create()
}

#[laravel::test(app=google_app)]
async fn google_registration(app: Application) -> laravel::Result<()> {
    let email = "member@example.test";
    let path = "/auth/google/callback";
    app.get("/login")
        .await
        .assert_see("Google でログイン")
        .assert_dont_see_html("name=\"password\"");
    app.post("/login")
        .form([("email", email), ("password", "password")])
        .await
        .assert_forbidden();
    let claims = json!({"exp":chrono::Utc::now().timestamp()+300});
    let _unverified = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("a")
            .unverified_email(email)
            .raw(claims.clone()),
    );
    app.get(path).await.assert_forbidden();
    assert!(accounts::by_email(email).await?.is_none());
    let _google = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("b")
            .verified_email(email)
            .raw(claims.clone()),
    );
    app.get(path).await.assert_redirect_to("/groups");
    let uid = accounts::by_email(email).await?.unwrap();
    assert!(accounts::groups(uid).await?.is_empty());
    app.get(path)
        .await
        .assert_authenticated_as(&User::find_or_fail(uid).await?);
    let _other = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("c").verified_email(email).raw(claims),
    );
    app.get(path).await.assert_status(409);
    Ok(())
}
#[laravel::test(app=google_app)]
async fn factor_and_revocation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    accounts::grant_system_admin(user.id).await?;
    app.get("/system")
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify");
    app.post("/system/change")
        .acting_as(&user)
        .form([("action", "grant")])
        .await
        .assert_redirect_to("/verify");
    let challenge = app.get("/verify").acting_as(&user).await;
    challenge.assert_ok();
    let setup = challenge.session("setup").unwrap().as_str().unwrap();
    let key = laravel::crypt::decrypt_string(setup)?;
    let totp = TOTP::new(
        Algorithm::SHA1,
        6,
        0,
        30,
        Secret::Encoded(key).to_bytes().unwrap(),
    )
    .unwrap();
    let code = totp.generate_current().unwrap();
    app.post("/verify")
        .acting_as(&user)
        .with_session(json!({"setup":setup}))
        .form([("code", &code)])
        .await
        .assert_redirect_to("/groups")
        .assert_session_has("verified_admin", user.id);
    let token = "one-time-test-value";
    let digest = format!(
        "{:x}",
        <sha2::Sha256 as sha2::Digest>::digest(token.as_bytes())
    );
    assert!(access::issue_recovery(user.id, &digest).await?);
    app.post("/recovery")
        .form([("recovery", token)])
        .await
        .assert_redirect_to("/verify");
    app.post("/recovery")
        .form([("recovery", token)])
        .await
        .assert_forbidden();
    let session = json!({"verified_admin":user.id});
    app.get("/system")
        .acting_as(&user)
        .with_session(session.clone())
        .await
        .assert_ok();
    assert!(access::reset_factor(user.id).await?);
    app.get("/system")
        .acting_as(&user)
        .with_session(session)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn invitation_lifecycle(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let user = User::factory().create().await?;
    let org = accounts::create_group("道院").await?.unwrap();
    accounts::set_membership(org, actor.id, "admin", 1).await?;
    let org_id = org.to_string();
    let session = json!({"org":org});
    let form = [("org", org_id.as_str()), ("email", user.email.as_str())];
    let issue = async || {
        let response = app
            .post("/members/invite")
            .acting_as(&actor)
            .with_session(session.clone())
            .form(form)
            .await;
        response.assert_redirect();
        response.session("invitation").unwrap()[1]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let old = issue().await;
    let new = issue().await;
    app.post("/join")
        .acting_as(&user)
        .form([("token", &old)])
        .await
        .assert_forbidden();
    app.post("/join")
        .acting_as(&actor)
        .form([("token", &new)])
        .await
        .assert_forbidden();
    app.post("/members/invite")
        .acting_as(&actor)
        .with_session(session.clone())
        .form([form[0], ("cancel", "1")])
        .await
        .assert_redirect();
    app.post("/join")
        .acting_as(&user)
        .form([("token", &new)])
        .await
        .assert_forbidden();
    let expired = issue().await;
    db::query!("UPDATE member_invites SET expires=CURRENT_TIMESTAMP")
        .update()
        .await?;
    app.post("/join")
        .acting_as(&user)
        .form([("token", &expired)])
        .await
        .assert_forbidden();
    let valid = issue().await;
    app.post("/join/preview")
        .acting_as(&user)
        .form([("token", &valid)])
        .await
        .assert_see("道院")
        .assert_see("招待を承諾");
    app.post("/join")
        .acting_as(&user)
        .form([("token", &valid)])
        .await
        .assert_redirect_to("/groups");
    app.post("/join")
        .acting_as(&user)
        .form([("token", &valid)])
        .await
        .assert_forbidden();
    assert_eq!(accounts::groups(user.id).await?[0].role, "viewer");
    accounts::grant_system_admin(actor.id).await?;
    for action in ["suspend", "restore"] {
        app.post("/system/change")
            .acting_as(&actor)
            .form([("uid", user.id.to_string().as_str()), ("action", action)])
            .await
            .assert_redirect();
        app.get("/groups").acting_as(&user).await.assert_forbidden();
    }
    app.get("/groups")
        .acting_as(&user)
        .with_session(json!({"generation":2}))
        .await
        .assert_ok();
    Ok(())
}
