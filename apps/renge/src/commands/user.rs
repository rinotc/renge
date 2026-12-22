use crate::models::User;
use laravel::{
    console::{Console, command},
    db,
    model::create,
    prelude::*,
};
use libs_shared_primitive::email::Email;
use std::io::IsTerminal;

/// Create a user, optionally as first administrator of a new organization.
#[command("renge:user")]
pub async fn user(
    name: String,
    email: String,
    #[arg(long)] org: Option<String>,
    console: &mut Console,
) -> laravel::Result<()> {
    let email = email.trim().to_lowercase();
    let password = if std::io::stdin().is_terminal() {
        console
            .password("パスワード（12文字以上）")
            .required(true)
            .await?
    } else {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        line.trim_end_matches(['\n', '\r']).to_owned()
    };
    if Email::try_new(email.clone()).is_err()
        || !(12..=72).contains(&password.len())
        || name.trim().is_empty()
        || org.as_ref().is_some_and(|v| v.trim().is_empty())
    {
        return Err(laravel::abort(422));
    }
    db::transaction(async |_| {
        let uid = create!(User {
            name: &name,
            email: &email,
            password: &password
        })
        .await?
        .id;
        if let Some(label) = org {
            let id = adapters_sqlite::accounts::create_group(&label)
                .await?
                .or_abort(500)?;
            adapters_sqlite::accounts::set_membership(id, uid, "admin", 1).await?;
        }
        Ok(())
    })
    .await
}

/// Grant system access to a trusted existing account without adding a membership.
#[command("renge:system-admin")]
pub async fn system_admin(email: String) -> laravel::Result<()> {
    let uid = adapters_sqlite::accounts::by_email(&email.trim().to_lowercase())
        .await?
        .or_abort(404)?;
    db::transaction(async |_| {
        adapters_sqlite::accounts::grant_system_admin(uid).await?;
        adapters_sqlite::system::record(None, "システム管理者付与", &format!("利用者 #{uid}")).await
    })
    .await
}
