use laravel::OrAbort;

/// Link a pre-verified Google subject to an existing local account.
#[laravel::console::command("renge:google")]
pub async fn link(email: String, subject: String) -> laravel::Result<()> {
    if subject.trim().is_empty() {
        return Err(laravel::abort(400));
    }
    let uid = adapters_sqlite::accounts::by_email(&email)
        .await?
        .or_abort(404)?;
    adapters_sqlite::accounts::link_google(&subject, uid).await
}
