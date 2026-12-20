use laravel::db::Transaction;
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "ALTER TABLE events ADD COLUMN note TEXT",
        "ALTER TABLE events ADD COLUMN source TEXT",
        "CREATE TABLE roles(org INTEGER NOT NULL,year INTEGER NOT NULL,role TEXT NOT NULL,leader INTEGER,assistant INTEGER,PRIMARY KEY(org,year,role),FOREIGN KEY(org,leader) REFERENCES memberships(org,uid),FOREIGN KEY(org,assistant) REFERENCES memberships(org,uid),FOREIGN KEY(org) REFERENCES organizations(id))",
        "CREATE TABLE tasks(org INTEGER NOT NULL,event TEXT NOT NULL,id TEXT NOT NULL,title TEXT NOT NULL,role TEXT,leader INTEGER,assistant INTEGER,anchor TEXT NOT NULL,offset_days INTEGER NOT NULL,due TEXT,state TEXT NOT NULL CHECK(state IN ('未着手','進行中','確認待ち','完了')),steps TEXT,url TEXT,PRIMARY KEY(org,event,id),FOREIGN KEY(org,event) REFERENCES events(org,id) ON DELETE CASCADE,FOREIGN KEY(org,leader) REFERENCES memberships(org,uid),FOREIGN KEY(org,assistant) REFERENCES memberships(org,uid))",
        "CREATE TABLE history(org INTEGER NOT NULL,event TEXT NOT NULL,task TEXT NOT NULL,actor INTEGER NOT NULL,leader INTEGER,assistant INTEGER,state TEXT NOT NULL,at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,FOREIGN KEY(org,event,task) REFERENCES tasks(org,event,id) ON DELETE CASCADE,FOREIGN KEY(org,actor) REFERENCES memberships(org,uid),FOREIGN KEY(org,leader) REFERENCES memberships(org,uid),FOREIGN KEY(org,assistant) REFERENCES memberships(org,uid))",
        "CREATE TABLE runs(org INTEGER NOT NULL,uid INTEGER NOT NULL,nonce TEXT NOT NULL,PRIMARY KEY(org,uid,nonce),FOREIGN KEY(org,uid) REFERENCES memberships(org,uid))",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
