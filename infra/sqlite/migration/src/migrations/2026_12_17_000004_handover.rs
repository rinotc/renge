use laravel::db::Transaction;
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE tasks ADD COLUMN checked TEXT NOT NULL DEFAULT '[]'")
        .statement()
        .await?;
    tx.query("CREATE TABLE reviews(org INTEGER NOT NULL,event TEXT NOT NULL,id TEXT NOT NULL,body TEXT NOT NULL,decision TEXT NOT NULL DEFAULT '審査待ち',actor INTEGER NOT NULL,PRIMARY KEY(org,event,id),FOREIGN KEY(org,event) REFERENCES events(org,id) ON DELETE CASCADE,FOREIGN KEY(org,actor) REFERENCES memberships(org,uid))").statement().await?;
    Ok(())
}
