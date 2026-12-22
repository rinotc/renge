use adapters_sqlite::accounts;
use app::models::User;
use laravel::{db, testing::prelude::*};

const FORM: [(&str, &str); 5] = [
    ("organization", " 第一道院 "),
    ("mode", "new"),
    ("email", "Admin@Example.test"),
    ("name", "道院長"),
    ("password", "test-password-123"),
];

#[laravel::test]
async fn system_access_is_independent(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let org = accounts::create_group("既存団体").await?.unwrap();
    accounts::set_membership(org, user.id, "admin", 1).await?;
    app.get("/system").await.assert_redirect();
    app.get("/groups")
        .acting_as(&user)
        .await
        .assert_dont_see("システム管理");
    app.get("/system").acting_as(&user).await.assert_forbidden();
    app.post("/system/tenants")
        .acting_as(&user)
        .form(FORM)
        .await
        .assert_forbidden();
    assert!(!accounts::group_exists("第一道院").await?);
    assert!(accounts::by_email("admin@example.test").await?.is_none());
    Ok(())
}

#[laravel::test]
async fn new_admin_can_login(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    accounts::grant_system_admin(actor.id).await?;
    app.get("/groups")
        .acting_as(&actor)
        .await
        .assert_see("システム管理");
    app.get("/system")
        .acting_as(&actor)
        .await
        .assert_ok()
        .assert_see("初期管理者");
    app.post("/system/tenants")
        .acting_as(&actor)
        .form(FORM)
        .await
        .assert_redirect()
        .assert_session_has("tenant_created", "第一道院");
    app.get("/system")
        .acting_as(&actor)
        .await
        .assert_see("第一道院")
        .assert_dont_see("test-password-123");
    assert!(accounts::groups(actor.id).await?.is_empty());
    let uid = accounts::by_email("admin@example.test").await?.unwrap();
    let groups = accounts::groups(uid).await?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].role, "admin");
    assert!(!accounts::is_system_admin(uid).await?);
    let org = groups[0].org;
    assert_eq!(
        db::query!("SELECT actor FROM tenant_creations WHERE org={org} AND initial_admin={uid}")
            .scalar::<u64>()
            .await?,
        Some(actor.id)
    );
    app.post("/login")
        .form([("email", "admin@example.test"), FORM[4]])
        .await
        .assert_redirect()
        .assert_authenticated_as(&User::find_or_fail(uid).await?);
    Ok(())
}

#[laravel::test]
async fn existing_account_and_conflicts(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    accounts::grant_system_admin(actor.id).await?;
    let user = User::factory().create().await?;
    let existing = [
        FORM[0],
        ("mode", "existing"),
        ("email", user.email.as_str()),
    ];
    app.post("/system/tenants")
        .acting_as(&actor)
        .form([FORM[0], existing[1], FORM[2]])
        .await
        .assert_redirect();
    let mut duplicate = FORM;
    duplicate[2] = existing[2];
    app.post("/system/tenants")
        .acting_as(&actor)
        .form(duplicate)
        .await
        .assert_redirect();
    assert!(!accounts::group_exists("第一道院").await?);
    app.post("/system/tenants")
        .acting_as(&actor)
        .form(existing)
        .await
        .assert_redirect()
        .assert_session_has("tenant_created", "第一道院");
    assert_eq!(accounts::groups(user.id).await?[0].role, "admin");
    app.post("/system/tenants")
        .acting_as(&actor)
        .form(FORM)
        .await
        .assert_redirect()
        .assert_session_has("tenant_error", "この団体名はすでに登録されています。");
    assert!(accounts::by_email("admin@example.test").await?.is_none());
    Ok(())
}

#[laravel::test]
async fn failed_audit_rolls_back_entire_creation(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    accounts::grant_system_admin(actor.id).await?;
    db::query!("CREATE TRIGGER reject_creation BEFORE INSERT ON tenant_creations BEGIN SELECT RAISE(ABORT,'audit unavailable'); END").statement().await?;
    app.post("/system/tenants")
        .acting_as(&actor)
        .form(FORM)
        .await
        .assert_server_error();
    assert!(!accounts::group_exists("第一道院").await?);
    assert!(accounts::by_email("admin@example.test").await?.is_none());
    assert_eq!(
        db::query!("SELECT count(*) FROM memberships")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    Ok(())
}

#[laravel::test]
async fn tenant_lifecycle(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let admin = User::factory().create().await?;
    accounts::grant_system_admin(actor.id).await?;
    let org = accounts::create_group("新道院").await?.unwrap();
    accounts::set_membership(org, admin.id, "admin", 1).await?;
    let id = org.to_string();
    let session = serde_json::json!({"org":org});
    app.get("/")
        .acting_as(&actor)
        .with_session(session.clone())
        .await
        .assert_forbidden();
    app.get(format!("/system?org={org}"))
        .acting_as(&actor)
        .await
        .assert_ok()
        .assert_see("利用停止")
        .assert_see("新道院 の設定");
    app.get(format!("/system?uid={}", admin.id))
        .acting_as(&actor)
        .await
        .assert_ok()
        .assert_see("システム管理者に追加");
    app.post("/system/change")
        .acting_as(&admin)
        .form([("action", "pause"), ("org", &id)])
        .await
        .assert_forbidden();
    app.post("/system/change")
        .acting_as(&actor)
        .form([("action", "rename"), ("org", &id), ("label", "北支部")])
        .await
        .assert_redirect();
    app.get("/system?q=xyz")
        .acting_as(&actor)
        .await
        .assert_dont_see_html(">北支部<");
    for (action, status) in [("pause", 403), ("resume", 200)] {
        app.post("/system/change")
            .acting_as(&actor)
            .form([("action", action), ("org", &id)])
            .await
            .assert_redirect();
        app.get("/")
            .acting_as(&admin)
            .with_session(session.clone())
            .await
            .assert_status(status);
        assert_eq!(
            accounts::groups(admin.id).await?.len(),
            usize::from(status == 200)
        );
    }
    app.get("/system")
        .acting_as(&actor)
        .await
        .assert_see("利用再開")
        .assert_see("北支部");
    Ok(())
}

#[laravel::test]
async fn handover_and_revocation(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let first = User::factory().create().await?;
    let next = User::factory().create().await?;
    accounts::grant_system_admin(actor.id).await?;
    let org = accounts::create_group("道院").await?.unwrap();
    accounts::set_membership(org, first.id, "admin", 1).await?;
    let id = org.to_string();
    let uid = first.id.to_string();
    let demote = [
        ("action", "demote"),
        ("org", id.as_str()),
        ("uid", uid.as_str()),
    ];
    app.post("/system/change")
        .acting_as(&actor)
        .form(demote)
        .await
        .assert_status(409);
    for (email, status) in [(&actor.email, 403), (&next.email, 302)] {
        app.post("/system/change")
            .acting_as(&actor)
            .form([("action", "promote"), ("email", email), ("org", &id)])
            .await
            .assert_status(status);
    }
    app.post("/system/change")
        .acting_as(&actor)
        .form(demote)
        .await
        .assert_redirect();
    assert_eq!(accounts::groups(first.id).await?[0].role, "viewer");
    assert_eq!(accounts::groups(next.id).await?[0].role, "admin");
    app.post("/system/change")
        .acting_as(&actor)
        .form([("action", "revoke"), ("uid", &actor.id.to_string())])
        .await
        .assert_forbidden();
    for action in ["grant", "revoke"] {
        app.post("/system/change")
            .acting_as(&actor)
            .form([("action", action), ("uid", &uid)])
            .await
            .assert_redirect();
        app.get("/system")
            .acting_as(&first)
            .await
            .assert_status(if action == "grant" { 200 } else { 403 });
    }
    Ok(())
}

#[laravel::test]
async fn notices_are_authenticated_and_withdrawable(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let member = User::factory().create().await?;
    accounts::grant_system_admin(actor.id).await?;
    let org = accounts::create_group("道院").await?.unwrap();
    accounts::set_membership(org, member.id, "admin", 1).await?;
    let publish = [
        ("action", "publish"),
        ("title", "保守予定"),
        ("body", "明日休止<script>alert(1)</script>"),
    ];
    app.post("/system/change")
        .acting_as(&member)
        .form(publish)
        .await
        .assert_forbidden();
    app.post("/system/change")
        .acting_as(&actor)
        .form([publish[0], publish[1], ("body", " ")])
        .await
        .assert_status(400);
    app.post("/system/change")
        .acting_as(&actor)
        .form(publish)
        .await
        .assert_redirect();
    app.get("/login").await.assert_dont_see("保守予定");
    for page in ["/groups", "/"] {
        app.get(page)
            .acting_as(&member)
            .with_session(serde_json::json!({"org":org}))
            .await
            .assert_ok()
            .assert_see("保守予定")
            .assert_see("明日休止")
            .assert_dont_see_html("<script>alert(1)</script>");
    }
    app.get("/system")
        .acting_as(&actor)
        .await
        .assert_see("掲載を取り下げる");
    let withdraw = [("action", "withdraw"), ("notice", "1")];
    app.post("/system/change")
        .acting_as(&member)
        .form(withdraw)
        .await
        .assert_forbidden();
    app.post("/system/change")
        .acting_as(&actor)
        .form(withdraw)
        .await
        .assert_redirect();
    app.post("/system/change")
        .acting_as(&actor)
        .form(withdraw)
        .await
        .assert_status(409);
    app.get("/groups")
        .acting_as(&member)
        .await
        .assert_dont_see("保守予定");
    app.get("/system")
        .acting_as(&actor)
        .await
        .assert_see("お知らせ掲載")
        .assert_see("お知らせ取り下げ")
        .assert_dont_see("明日休止");
    Ok(())
}
