use laravel::db::Transaction;
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE suspended_orgs(org INTEGER PRIMARY KEY REFERENCES organizations(id))",
        "CREATE TRIGGER keep_system_admin BEFORE DELETE ON system_admins WHEN (SELECT count(*) FROM system_admins)=1 BEGIN SELECT RAISE(ABORT,'last system admin'); END",
        "CREATE TABLE system_log(id INTEGER PRIMARY KEY, actor INTEGER REFERENCES users(id), action TEXT NOT NULL, target TEXT NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)",
        "INSERT INTO system_log(actor,action,target,created_at) SELECT actor,'団体作成','団体 #'||org||' 管理者 #'||initial_admin,created_at FROM tenant_creations",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
