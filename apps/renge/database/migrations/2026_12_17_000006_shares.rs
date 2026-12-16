use laravel::db::Transaction;
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE invitations(org INTEGER PRIMARY KEY REFERENCES organizations(id), code TEXT NOT NULL UNIQUE, expires TEXT NOT NULL)",
        "CREATE TABLE shares(id TEXT PRIMARY KEY,host INTEGER NOT NULL,event TEXT NOT NULL,guest INTEGER NOT NULL REFERENCES organizations(id),label TEXT NOT NULL,mode TEXT NOT NULL CHECK(mode IN ('雛形','合同')),accepted INTEGER NOT NULL DEFAULT 0,headcount INTEGER,used INTEGER NOT NULL DEFAULT 0,CHECK(host<>guest),UNIQUE(host,event,guest),FOREIGN KEY(host,event) REFERENCES events(org,id) ON DELETE CASCADE)",
        "CREATE TABLE shared_steps(share TEXT NOT NULL REFERENCES shares(id) ON DELETE CASCADE,title TEXT NOT NULL,anchor TEXT NOT NULL,days INTEGER NOT NULL)",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
