use laravel::testing::prelude::*;

#[laravel::test]
async fn discovers_app_commands(app: Application) -> laravel::Result<()> {
    app.command("list")
        .await
        .assert_successful()
        .assert_output_contains("renge:user")
        .assert_output_contains("renge:system-admin")
        .assert_output_contains("renge:google")
        .assert_output_contains("renge:remind")
        .assert_output_contains("renge:sample");
    Ok(())
}
