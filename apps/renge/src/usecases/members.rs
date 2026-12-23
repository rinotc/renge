use adapters_sqlite::events as storage;
use domains_event::{fields, schedule::Event};
pub async fn validate_members(e: &Event) -> laravel::Result<()> {
    let members = storage::members(e.org).await?;
    if fields::users(&e.fields).any(|uid| {
        !members
            .iter()
            .any(|m| m.uid == uid && (Some(uid) != e.owner || m.role != "viewer"))
    }) {
        return Err(laravel::abort(403));
    }
    Ok(())
}
