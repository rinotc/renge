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
) -> laravel::Result<Result<i64, &'static str>> {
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
        if uid == actor {
            return Ok(Err("自分を初期管理者には指定できません。"));
        }
        if adapters_sqlite::access::access(uid)
            .await?
            .or_abort(404)?
            .suspended
            != 0
        {
            return Ok(Err("利用停止中のアカウントは指定できません。"));
        }
        let org = accounts::create_group(label).await?.or_abort(500)?;
        accounts::set_membership(org, uid, "admin", 1).await?;
        accounts::record_creation(org, actor, uid).await?;
        adapters_sqlite::system::record(
            Some(actor),
            "団体作成",
            &format!("団体 #{org} 管理者 #{uid}"),
        )
        .await?;
        Ok(Ok(org))
    })
    .await
}

use adapters_sqlite::system as ops;

pub enum Change<'a> {
    Suspend(u64, bool),
    Publish(&'a str, &'a str),
    Withdraw(i64),
    Rename(i64, &'a str),
    Pause(i64, bool),
    Promote(i64, &'a str),
    Demote(i64, u64),
    Operator(u64, bool),
}

pub async fn change(actor: u64, change: Change<'_>) -> laravel::Result<()> {
    db::transaction(async |_| {
        authorize(actor).await?;
        let (action, target) = match change {
            Change::Suspend(uid, paused) => {
                if uid == actor {
                    return Err(laravel::abort(403));
                }
                if !adapters_sqlite::access::suspend(uid, paused).await? {
                    return Err(laravel::abort(409));
                }
                (
                    if paused {
                        "利用者停止"
                    } else {
                        "利用者再開"
                    },
                    format!("利用者 #{uid}"),
                )
            }
            Change::Publish(title, body) => {
                let title = title.trim();
                let body = body.trim();
                if !(1..=80).contains(&title.chars().count())
                    || !(1..=2000).contains(&body.chars().count())
                {
                    return Err(laravel::abort(400));
                }
                let id = ops::publish(title, body).await?.or_abort(500)?;
                ("お知らせ掲載", format!("お知らせ #{id} {title}"))
            }
            Change::Withdraw(id) => {
                if !ops::withdraw(id).await? {
                    return Err(laravel::abort(409));
                }
                ("お知らせ取り下げ", format!("お知らせ #{id}"))
            }
            Change::Rename(org, label) => {
                let old = ops::org_name(org).await?.or_abort(404)?;
                let label = label.trim();
                if label.is_empty() || label.chars().count() > 100 {
                    return Err(laravel::abort(400));
                }
                if accounts::group_exists(label).await? {
                    return Err(laravel::abort(409));
                }
                ops::rename(org, label).await?;
                ("団体名変更", format!("団体 #{org} {old} → {label}"))
            }
            Change::Pause(org, paused) => {
                ops::org_name(org).await?.or_abort(404)?;
                if !ops::pause(org, paused).await? {
                    return Err(laravel::abort(409));
                }
                (
                    if paused {
                        "利用停止"
                    } else {
                        "利用再開"
                    },
                    format!("団体 #{org}"),
                )
            }
            Change::Promote(org, email) => {
                ops::org_name(org).await?.or_abort(404)?;
                let uid = accounts::by_email(&email.trim().to_lowercase())
                    .await?
                    .or_abort(404)?;
                if uid == actor {
                    return Err(laravel::abort(403));
                }
                if adapters_sqlite::access::access(uid)
                    .await?
                    .or_abort(404)?
                    .suspended
                    != 0
                {
                    return Err(laravel::abort(409));
                }
                accounts::set_membership(org, uid, "admin", 1).await?;
                ("団体管理者付与", format!("団体 #{org} 利用者 #{uid}"))
            }
            Change::Demote(org, uid) => {
                if accounts::admin_count(org).await?.unwrap_or_default() < 2
                    || !ops::demote(org, uid).await?
                {
                    return Err(laravel::abort(409));
                }
                ("閲覧者に変更", format!("団体 #{org} 利用者 #{uid}"))
            }
            Change::Operator(uid, grant) => {
                if uid == actor {
                    return Err(laravel::abort(403));
                }
                User::find_or_fail(uid).await?;
                if grant {
                    if accounts::is_system_admin(uid).await? {
                        return Err(laravel::abort(409));
                    }
                    accounts::grant_system_admin(uid).await?;
                } else if !ops::revoke(uid).await? {
                    return Err(laravel::abort(409));
                }
                (
                    if grant {
                        "システム管理者付与"
                    } else {
                        "システム管理者解除"
                    },
                    format!("利用者 #{uid}"),
                )
            }
        };
        ops::record(Some(actor), action, &target).await
    })
    .await
}
