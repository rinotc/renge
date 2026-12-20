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
