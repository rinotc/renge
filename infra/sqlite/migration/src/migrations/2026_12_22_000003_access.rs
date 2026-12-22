use laravel::db::Transaction;
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE account_access(
            uid INTEGER PRIMARY KEY REFERENCES users(id),
            suspended INTEGER NOT NULL DEFAULT 0,
            generation INTEGER NOT NULL DEFAULT 0,
            factor TEXT, last_step INTEGER NOT NULL DEFAULT -1
        )",
        "INSERT INTO account_access(uid) SELECT id FROM users",
        "CREATE TRIGGER account_created AFTER INSERT ON users BEGIN
            INSERT INTO account_access(uid) VALUES(NEW.id);
        END",
        "CREATE TABLE recovery_codes(
            uid INTEGER PRIMARY KEY REFERENCES system_admins(uid) ON DELETE CASCADE,
            digest TEXT NOT NULL UNIQUE, generation INTEGER NOT NULL, expires TEXT NOT NULL
        )",
        "CREATE TABLE member_invites(
            id INTEGER PRIMARY KEY, org INTEGER NOT NULL REFERENCES organizations(id),
            issuer INTEGER NOT NULL REFERENCES users(id), email TEXT NOT NULL,
            digest TEXT NOT NULL UNIQUE, expires TEXT NOT NULL,
            UNIQUE(org,email)
        )",
        "CREATE INDEX membership_user ON memberships(uid,active,role)",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
