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
