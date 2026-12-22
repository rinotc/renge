use app::models::User;
use laravel::testing::prelude::*;
#[laravel::test]
async fn login(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    app.get("/login").await.assert_ok().assert_see("蓮華");
    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_redirect()
        .assert_authenticated_as(&user);
    app.get("/").acting_as(&user).await.assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn login_with_user_id(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let id = user.id.to_string();
    for (identifier, password) in [(id.as_str(), "wrong"), ("99999999999999999999", "password")] {
        app.post("/login")
            .form([("email", identifier), ("password", password)])
            .await
            .assert_guest();
    }
    app.post("/login")
        .form([("email", id.as_str()), ("password", "password")])
        .await
        .assert_redirect()
        .assert_authenticated_as(&user);
    Ok(())
}
