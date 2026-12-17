use laravel::db::Transaction;
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE organizations(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE)",
        "CREATE TABLE memberships(org INTEGER NOT NULL REFERENCES organizations(id), uid INTEGER NOT NULL REFERENCES users(id), role TEXT NOT NULL CHECK(role IN ('admin','staff','viewer')), active INTEGER NOT NULL DEFAULT 1 CHECK(active IN(0,1)), PRIMARY KEY(org,uid))",
        "CREATE TRIGGER protect_admin BEFORE UPDATE ON memberships WHEN OLD.active AND OLD.role='admin' AND (NOT NEW.active OR NEW.role!='admin' OR NEW.org!=OLD.org OR NEW.uid!=OLD.uid) AND NOT EXISTS(SELECT 1 FROM memberships WHERE org=OLD.org AND active AND role='admin' AND uid!=OLD.uid) BEGIN SELECT RAISE(ABORT,'last admin'); END",
        "CREATE TRIGGER keep_admin BEFORE DELETE ON memberships WHEN OLD.active AND OLD.role='admin' AND NOT EXISTS(SELECT 1 FROM memberships WHERE org=OLD.org AND active AND role='admin' AND uid!=OLD.uid) BEGIN SELECT RAISE(ABORT,'last admin'); END",
        "CREATE TABLE events(org INTEGER NOT NULL REFERENCES organizations(id), id TEXT NOT NULL, title TEXT NOT NULL, description TEXT, location TEXT, starts_at TEXT, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, year INTEGER NOT NULL, day TEXT, month INTEGER CHECK(month BETWEEN 1 AND 12), end_day TEXT, status TEXT NOT NULL CHECK(status IN ('確定','仮','月のみ','未定','中止')), external TEXT, internal TEXT, payment TEXT, publication TEXT, owner INTEGER, kind TEXT NOT NULL DEFAULT '通常' CHECK(kind IN ('通常','単発','雛形')), PRIMARY KEY(org,id), FOREIGN KEY(org,owner) REFERENCES memberships(org,uid))",
        "CREATE TABLE participants(org INTEGER NOT NULL, event TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, email TEXT NOT NULL, attendance TEXT NOT NULL DEFAULT 'pending' CHECK(attendance IN ('pending','attending','declined')), created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, PRIMARY KEY(org,event,id), FOREIGN KEY(org,event) REFERENCES events(org,id) ON DELETE CASCADE)",
        "CREATE TABLE imports(source TEXT PRIMARY KEY, org INTEGER NOT NULL REFERENCES organizations(id), imported_at TEXT DEFAULT CURRENT_TIMESTAMP)",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
