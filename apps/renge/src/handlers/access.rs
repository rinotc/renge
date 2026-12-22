use super::google;
use crate::models::User;
use adapters_sqlite::{
    access::{self, Access},
    system,
};
use laravel::{
    auth::Auth,
    crypt, db,
    prelude::*,
    rate_limit::{self, Limit},
    view::View,
};
use totp_rs::{Algorithm, Secret, TOTP};

pub fn local_password() -> bool {
    let env = &laravel::config().app.env;
    !google::enabled() && (env.is_local() || env.as_str() == "testing")
}

async fn current(uid: u64, session: &Session) -> laravel::Result<Access> {
    let state = access::access(uid).await?.or_abort(403)?;
    if state.suspended != 0 || state.generation != session.get::<i64>("generation").unwrap_or(0) {
        session.invalidate()?;
        return Err(laravel::abort(403));
    }
    Ok(state)
}
fn needs_factor(state: &Access) -> bool {
    state.factor.is_some() || (state.admin != 0 && !local_password())
}

#[laravel::http::middleware]
pub async fn guard(request: Request, next: laravel::http::Next) -> laravel::Result<Response> {
    let uid = request.user::<User>().await?.or_abort(403)?.id;
    let session = request.session()?;
    let state = current(uid, session).await?;
    if needs_factor(&state) && session.get::<u64>("verified_admin") != Some(uid) {
        return Ok(Redirect::to("/verify").into_response());
    }
    Ok(next.run(request).await)
}
pub async fn signed_in(
    auth: Auth<User>,
    session: Session,
    uid: u64,
    method: &str,
) -> laravel::Result<Redirect> {
    let state = access::access(uid).await?.or_abort(403)?;
    if state.suspended != 0 {
        auth.logout().await?;
        return Err(laravel::abort(403));
    }
    session.forget("verified_admin");
    session.forget("setup");
    session.forget("org");
    session.put("generation", state.generation);
    let action = if needs_factor(&state) {
        "一次認証成功"
    } else {
        "ログイン"
    };
    system::record(Some(uid), action, method).await?;
    Ok(Redirect::to(if needs_factor(&state) {
        "/verify"
    } else {
        "/groups"
    }))
}

pub async fn challenge(user: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let state = current(user.id, &session).await?;
    let key = if state.factor.is_none() && needs_factor(&state) {
        let cipher = match session.get::<String>("setup") {
            Some(cipher) => cipher,
            None => crypt::encrypt_string(&Secret::generate_secret().to_encoded().to_string())?,
        };
        session.put("setup", &cipher);
        Some(crypt::decrypt_string(&cipher)?)
    } else {
        None
    };
    let error: Option<bool> = session.get("invalid_code");
    Ok(view("verify", data! {key=>key,error=>error}))
}
#[laravel::input]
struct Code {
    code: String,
}
pub async fn verify(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    let uid = user.id;
    let session = req.session()?;
    let state = current(uid, session).await?;
    if !needs_factor(&state) {
        return Err(laravel::abort(403));
    }
    if rate_limit::attempt(&format!("factor-{uid}"), Limit::per_minute(5))
        .await?
        .is_err()
    {
        return Err(laravel::abort(429));
    }
    let cipher = state
        .factor
        .or_else(|| session.get::<String>("setup"))
        .or_abort(403)?;
    let key = crypt::decrypt_string(&cipher)?;
    let bytes = Secret::Encoded(key)
        .to_bytes()
        .map_err(|_| laravel::abort(500))?;
    let totp = TOTP::new(Algorithm::SHA1, 6, 0, 30, bytes).map_err(|_| laravel::abort(500))?;
    let now = chrono::Utc::now().timestamp();
    if !totp.check(req.parse::<Code>()?.code.trim(), now as u64) {
        session.flash("invalid_code", true);
        return Ok(Redirect::to("/verify"));
    }
    db::transaction(async |_| {
        if !access::verify_step(uid, state.generation, &cipher, now / 30).await? {
            return Err(laravel::abort(409));
        }
        system::record(Some(uid), "ログイン", "追加認証完了").await
    })
    .await?;
    session.regenerate()?;
    session.forget("setup");
    session.put("verified_admin", uid);
    Ok(Redirect::to("/groups"))
}

#[laravel::input]
struct Recovery {
    recovery: String,
}
pub async fn recover(
    auth: Auth<User>,
    session: Session,
    req: Request,
) -> laravel::Result<Redirect> {
    let digest = crate::usecases::digest(req.parse::<Recovery>()?.recovery.trim());
    let uid = access::consume_recovery(&digest).await?.or_abort(403)?;
    let user = User::find_or_fail(uid).await?;
    auth.login(&user).await?;
    signed_in(auth, session, uid, "緊急コード").await
}
