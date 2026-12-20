use crate::models::User;
use adapters_sqlite::accounts;
use laravel::{db, model::create, prelude::*};
use libs_shared_primitive::email::Email;

pub async fn authorize(uid: u64) -> laravel::Result<()> {
    if !accounts::is_system_admin(uid).await? {
        return Err(laravel::abort(403));
    }
    Ok(())
}

pub enum InitialAdmin {
    Existing,
    New { name: String, password: String },
}

pub async fn provision(
    actor: u64,
    label: &str,
    email: &str,
    admin: InitialAdmin,
) -> laravel::Result<Result<(), &'static str>> {
    let label = label.trim();
    let email = email.trim().to_lowercase();
    db::transaction(async |_| {
        authorize(actor).await?;
        if label.is_empty() || label.chars().count() > 100 {
            return Ok(Err("団体名を1〜100文字で入力してください。"));
        }
        if Email::try_new(email.clone()).is_err() {
            return Ok(Err("メールアドレスを確認してください。"));
        }
        if accounts::group_exists(label).await? {
            return Ok(Err("この団体名はすでに登録されています。"));
        }
        let uid = match (admin, accounts::by_email(&email).await?) {
            (InitialAdmin::Existing, Some(uid)) => uid,
            (InitialAdmin::Existing, None) => {
                return Ok(Err(
                    "該当するアカウントがありません。メールアドレスを確認してください。",
                ));
            }
            (InitialAdmin::New { .. }, Some(_)) => {
                return Ok(Err(
                    "登録済みのメールアドレスです。既存アカウントを選択してください。",
                ));
            }
            (InitialAdmin::New { name, password }, None) => {
                let name = name.trim();
                if name.is_empty()
                    || name.chars().count() > 100
                    || !(12..=72).contains(&password.len())
                    || password.trim().is_empty()
                {
                    return Ok(Err(
                        "氏名は1〜100文字、パスワードは12〜72バイトで入力してください。",
                    ));
                }
                create!(User {
                    name: name,
                    email: &email,
                    password: &password
                })
                .await?
                .id
            }
        };
        let org = accounts::create_group(label).await?.or_abort(500)?;
        accounts::set_membership(org, uid, "admin", 1).await?;
        accounts::record_creation(org, actor, uid).await?;
        Ok(Ok(()))
    })
    .await
}
