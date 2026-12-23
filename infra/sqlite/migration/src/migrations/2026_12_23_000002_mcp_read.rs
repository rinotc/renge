use laravel::db::Transaction;
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE mcp_notes(org INTEGER NOT NULL,event TEXT NOT NULL,body TEXT NOT NULL,PRIMARY KEY(org,event),FOREIGN KEY(org,event) REFERENCES events(org,id) ON DELETE CASCADE)").statement().await?;
    Ok(())
}
