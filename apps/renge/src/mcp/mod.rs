mod proposal;
mod rpc;
use crate::{
    models::User,
    tenant::{Membership, Policy},
    usecases::digest,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use laravel::{db, http::Json, prelude::*, view::View};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

pub fn routes(r: &mut Router) {
    r.get("/.well-known/oauth-protected-resource/mcp", resource);
    r.get("/.well-known/oauth-authorization-server", metadata);
    r.post("/oauth/register", register);
    r.post("/oauth/token", token);
    r.post("/mcp", rpc::handle);
}
pub fn web(r: &mut Router) {
    r.get("/connections", settings);
    r.get("/proposals/{id}", proposal::show);
    r.post("/proposals/{id}", proposal::confirm);
    r.post("/connections/note", rpc::note);
    r.post("/connections", change);
    r.get("/oauth/authorize", consent);
    r.post("/oauth/authorize", approve);
}
fn issuer() -> laravel::Result<String> {
    if laravel::config().app.env.as_str() == "testing" {
        return Ok("https://renge.test".into());
    }
    let v = std::env::var("RENGE_MCP_ORIGIN").unwrap_or_default();
    if !v.starts_with("https://")
        || !Url::parse(&v).is_ok_and(|u| u.origin().ascii_serialization() == v)
    {
        return Err(laravel::abort(404));
    }
    Ok(v)
}
fn callback(uri: &str) -> bool {
    let Ok(u) = Url::parse(uri) else { return false };
    if u.fragment().is_some()
        || u.query().is_some()
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return false;
    }
    let allowed = if laravel::config().app.env.as_str() == "testing" {
        "https://client.test/callback".into()
    } else {
        std::env::var("RENGE_MCP_CALLBACKS").unwrap_or_default()
    };
    allowed.split(',').any(|s| s.trim() == uri)
        && (u.scheme() == "https"
            || (u.scheme() == "http"
                && matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))))
}
fn reply(v: Value) -> Response {
    Json(v).into_response()
}
async fn resource() -> laravel::Result<Response> {
    let i = issuer()?;
    Ok(reply(
        json!({"resource":format!("{i}/mcp"),"authorization_servers":[i],"scopes_supported":["read","propose"]}),
    ))
}
async fn metadata() -> laravel::Result<Response> {
    let i = issuer()?;
    Ok(reply(
        json!({"issuer":i,"authorization_endpoint":format!("{i}/oauth/authorize"),"registration_endpoint":format!("{i}/oauth/register"),"token_endpoint":format!("{i}/oauth/token"),"token_endpoint_auth_methods_supported":["none"],"response_types_supported":["code"],"grant_types_supported":["authorization_code"],"code_challenge_methods_supported":["S256"],"scopes_supported":["read","propose"]}),
    ))
}
async fn register(req: Request) -> laravel::Result<Response> {
    issuer()?;
    let v: Value = serde_json::from_slice(req.content().or_abort(400)?)
        .ok()
        .or_abort(400)?;
    let uris = v["redirect_uris"].as_array().or_abort(400)?;
    if uris.len() != 1 || !uris[0].as_str().is_some_and(callback) {
        return Ok(reply(json!({"error":"invalid_redirect_uri"})).with_status(400));
    }
    Ok(reply(json!({"client_id":digest(uris[0].as_str().unwrap()),"redirect_uris":uris,"token_endpoint_auth_method":"none","grant_types":["authorization_code"],"response_types":["code"]})).with_status(201))
}
#[derive(db::FromRow, Serialize)]
struct Grant {
    id: String,
    callback: String,
    scope: String,
}
async fn settings(user: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let s = Membership::current(&user, &session).await?;
    let org = s.org;
    let uid = s.uid;
    let enabled: Option<i64> = db::query!("SELECT org FROM mcp_enabled WHERE org={org}")
        .scalar()
        .await?;
    let grants:Vec<Grant>=db::query!("SELECT id,callback,scope FROM mcp_grants WHERE org={org} AND uid={uid} AND expires>unixepoch()").select_as().await?;
    Ok(view(
        "connections",
        data! {s=>s,enabled=>enabled,grants=>grants,configured=>issuer().is_ok()},
    ))
}
#[laravel::input]
struct Change {
    action: String,
}
async fn change(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let s = Membership::write(&user, &req).await?;
        let org = s.org;
        let uid = s.uid;
        let action = req.parse::<Change>()?.action;
        if action == "enable" || action == "disable" {
            user.authorize(Policy::admin, &s).await?;
            if action == "enable" {
                issuer()?;
                db::query!("INSERT OR IGNORE INTO mcp_enabled VALUES({org})")
                    .insert()
                    .await?;
            } else {
                db::query!("DELETE FROM mcp_enabled WHERE org={org}")
                    .delete()
                    .await?;
            }
        } else {
            db::query!("DELETE FROM mcp_grants WHERE org={org} AND uid={uid} AND id={action}")
                .delete()
                .await?;
        }
        Ok(Redirect::to("/connections"))
    })
    .await
}
#[derive(Deserialize, Serialize)]
struct AuthRequest {
    client_id: String,
    redirect_uri: String,
    state: String,
    code_challenge: String,
    code_challenge_method: String,
    response_type: String,
    resource: String,
    scope: Option<String>,
}
async fn consent(user: Authenticated<User>, req: Request) -> laravel::Result<View> {
    let a: AuthRequest = serde_urlencoded::from_str(req.uri().query().unwrap_or_default())
        .ok()
        .or_abort(400)?;
    if !callback(&a.redirect_uri)
        || a.client_id != digest(&a.redirect_uri)
        || a.resource != format!("{}/mcp", issuer()?)
        || a.response_type != "code"
        || a.code_challenge_method != "S256"
        || a.state.is_empty()
        || !URL_SAFE_NO_PAD
            .decode(&a.code_challenge)
            .is_ok_and(|c| c.len() == 32)
    {
        return Err(laravel::abort(400));
    }
    let groups = adapters_sqlite::accounts::groups(user.id).await?;
    let mut choices = Vec::new();
    for s in groups {
        let org = s.org;
        if db::query!("SELECT org FROM mcp_enabled WHERE org={org}")
            .scalar::<i64>()
            .await?
            .is_some()
        {
            choices.push(s);
        }
    }
    if choices.is_empty() {
        return Err(laravel::abort(403));
    }
    let propose = a
        .scope
        .as_deref()
        .is_none_or(|v| v.split_whitespace().any(|s| s == "propose"));
    let nonce = Uuid::new_v4().to_string();
    req.session()?.put("mcp_request", (&nonce, user.id, &a));
    Ok(view(
        "consent",
        data! {choices=>choices,callback=>a.redirect_uri,nonce=>nonce,propose=>propose},
    ))
}
#[laravel::input]
struct Choice {
    org: i64,
    nonce: String,
    scope: String,
}
async fn approve(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    let session = req.session()?;
    let (nonce, uid, a): (String, u64, AuthRequest) = session.get("mcp_request").or_abort(403)?;
    let Choice {
        org,
        nonce: given,
        scope,
    } = req.parse::<Choice>()?;
    if uid != user.id
        || nonce != given
        || !callback(&a.redirect_uri)
        || !(scope == "read"
            || scope == "read propose"
                && a.scope
                    .as_deref()
                    .is_none_or(|v| v.split_whitespace().any(|s| s == "propose")))
    {
        return Err(laravel::abort(403));
    }
    session.forget("mcp_request");
    let i = issuer()?;
    let code = Uuid::new_v4().simple().to_string();
    let hash = digest(&code);
    let client = a.client_id;
    let uri = a.redirect_uri;
    let challenge = a.code_challenge;
    db::transaction(async |_|{
 Membership::load(&user,org).await?;
 let generation=session.get::<i64>("generation").unwrap_or(0);
 if db::query!("INSERT INTO mcp_grants(id,org,uid,generation,issuer,client,callback,scope,challenge,code,expires)
 SELECT {nonce},{org},{uid},{generation},{i},{client},{uri},{scope},{challenge},{hash},unixepoch()+120 FROM mcp_enabled WHERE org={org} RETURNING org").scalar::<i64>().await?.is_none(){return Err(laravel::abort(403))}
 Ok(())
 }).await?;
    let mut target = Url::parse(&uri).ok().or_abort(400)?;
    target
        .query_pairs_mut()
        .append_pair("code", &code)
        .append_pair("state", &a.state)
        .append_pair("iss", &i);
    Ok(Redirect::to(target.to_string()))
}
#[derive(Deserialize)]
struct Exchange {
    grant_type: String,
    client_id: String,
    redirect_uri: String,
    code: String,
    code_verifier: String,
    resource: String,
}
async fn token(req: Request) -> laravel::Result<Response> {
    let i = issuer()?;
    let invalid = || reply(json!({"error":"invalid_grant"})).with_status(400);
    let Ok(x) = serde_urlencoded::from_bytes::<Exchange>(req.content().or_abort(400)?) else {
        return Ok(invalid());
    };
    if x.grant_type != "authorization_code"
        || x.resource != format!("{i}/mcp")
        || !callback(&x.redirect_uri)
        || !(43..=128).contains(&x.code_verifier.len())
    {
        return Ok(invalid());
    }
    let pkce = URL_SAFE_NO_PAD.encode(Sha256::digest(x.code_verifier.as_bytes()));
    let code = digest(&x.code);
    let client = x.client_id;
    let uri = x.redirect_uri;
    let raw = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let hash = digest(&raw);
    let scope:Option<String>=db::query!("UPDATE mcp_grants SET token={hash},code=NULL,expires=unixepoch()+3600 WHERE code={code} AND expires>unixepoch() AND client={client} AND callback={uri} AND issuer={i} AND challenge={pkce} RETURNING scope").scalar().await?;
    Ok(match scope {
        Some(scope) => {
            reply(json!({"access_token":raw,"token_type":"Bearer","expires_in":3600,"scope":scope}))
        }
        None => invalid(),
    })
}
