use laravel::db::Transaction;
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE google_accounts(subject TEXT PRIMARY KEY, uid INTEGER NOT NULL UNIQUE REFERENCES users(id))").statement().await?;
    Ok(())
}
