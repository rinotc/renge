use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE system_admins(uid INTEGER PRIMARY KEY REFERENCES users(id))")
        .statement()
        .await?;
    tx.query(
        "CREATE TABLE tenant_creations(
        org INTEGER PRIMARY KEY REFERENCES organizations(id),
        actor INTEGER NOT NULL REFERENCES users(id),
        initial_admin INTEGER NOT NULL REFERENCES users(id),
        created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
    )",
    )
    .statement()
    .await?;
    Ok(())
}
