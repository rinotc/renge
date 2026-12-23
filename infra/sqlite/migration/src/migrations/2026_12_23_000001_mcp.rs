use laravel::db::Transaction;
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE mcp_enabled(org INTEGER PRIMARY KEY REFERENCES organizations(id))",
        "CREATE TABLE mcp_grants(
 id TEXT PRIMARY KEY, org INTEGER NOT NULL REFERENCES mcp_enabled(org) ON DELETE CASCADE,
 uid INTEGER NOT NULL, generation INTEGER NOT NULL, issuer TEXT NOT NULL,
 client TEXT NOT NULL, callback TEXT NOT NULL, scope TEXT NOT NULL,
 challenge TEXT NOT NULL, code TEXT UNIQUE, token TEXT UNIQUE, expires INTEGER NOT NULL,
 FOREIGN KEY(org,uid) REFERENCES memberships(org,uid) ON DELETE CASCADE)",
        "CREATE TRIGGER mcp_leave AFTER UPDATE OF active,role ON memberships WHEN new.active=0 OR old.role!=new.role BEGIN DELETE FROM mcp_grants WHERE org=new.org AND uid=new.uid; END",
        "CREATE TRIGGER mcp_stop AFTER INSERT ON suspended_orgs BEGIN DELETE FROM mcp_enabled WHERE org=new.org; END",
        "CREATE TRIGGER mcp_reset AFTER UPDATE OF generation,suspended ON account_access BEGIN DELETE FROM mcp_grants WHERE uid=new.uid; END",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
