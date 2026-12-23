use laravel::db::Transaction;
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE mcp_proposals(id TEXT PRIMARY KEY,connection TEXT NOT NULL REFERENCES mcp_grants(id) ON DELETE CASCADE,plan TEXT NOT NULL,expires INTEGER NOT NULL)").statement().await?;
    tx.query("CREATE TABLE mcp_history(id TEXT NOT NULL,org INTEGER NOT NULL,uid INTEGER NOT NULL,client TEXT NOT NULL,operation TEXT NOT NULL,target TEXT NOT NULL,result TEXT NOT NULL,at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,PRIMARY KEY(id,result))").statement().await?;
    Ok(())
}
