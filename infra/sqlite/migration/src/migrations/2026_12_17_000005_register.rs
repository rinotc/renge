use laravel::db::Transaction;
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "ALTER TABLE participants ADD COLUMN paid INTEGER NOT NULL DEFAULT 0 CHECK(paid IN(0,1))",
        "CREATE TABLE applications(org INTEGER NOT NULL,event TEXT NOT NULL,uid INTEGER NOT NULL,person TEXT NOT NULL,PRIMARY KEY(org,event,uid),UNIQUE(org,event,person),FOREIGN KEY(org,event,person) REFERENCES participants(org,event,id) ON DELETE CASCADE,FOREIGN KEY(org,uid) REFERENCES memberships(org,uid))",
        "CREATE TABLE reminders(org INTEGER NOT NULL,event TEXT NOT NULL,person TEXT NOT NULL,day TEXT NOT NULL,recipient TEXT NOT NULL CHECK(recipient='test-only'),message TEXT NOT NULL,PRIMARY KEY(org,event,person,day),FOREIGN KEY(org,event,person) REFERENCES participants(org,event,id) ON DELETE CASCADE)",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
