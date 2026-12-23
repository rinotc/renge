use super::*;
use crate::tenant::Scope;
use adapters_sqlite::{accounts, events};
#[derive(db::FromRow)]
struct Access {
    uid: u64,
    org: i64,
    callback: String,
    id: String,
    scope: String,
}
async fn access(req: &Request, i: &str) -> laravel::Result<Option<(Scope, Access)>> {
    let Some(raw) = req.bearer_token() else {
        return Ok(None);
    };
    let hash = digest(raw);
    let grant:Option<Access>=db::query!("SELECT g.uid,g.org,g.callback,g.id,g.scope FROM mcp_grants g JOIN account_access a ON a.uid=g.uid AND g.generation=a.generation JOIN mcp_enabled m ON m.org=g.org WHERE g.token={hash} AND g.issuer={i} AND g.expires>unixepoch() AND g.scope IN ('read','read propose')").select_one_as().await?;
    match grant {
        Some(g) if callback(&g.callback) => {
            Ok(accounts::membership(g.uid, g.org).await?.map(|s| (s, g)))
        }
        _ => Ok(None),
    }
}
fn safe(v: &str) -> bool {
    !v.contains(['@', '＠'])
        && v.chars().filter(|c| c.is_numeric()).count() < 9
        && !v.contains("://")
}
pub(super) fn clean(v: &str) -> &str {
    if safe(v) { v } else { "（非公開）" }
}
#[laravel::input]
struct Note {
    event: String,
    body: Option<String>,
}
pub(super) async fn note(user: Authenticated<User>, req: Request) -> laravel::Result<Redirect> {
    db::transaction(async |_|{
 let s=Membership::write(&user,&req).await?;
 user.authorize(Policy::admin,&s).await?;
 let org=s.org;
 let Note{event,body}=req.parse::<Note>()?;
 events::find(org,&event).await?.or_abort(404)?;
 let body=body.unwrap_or_default();
 if body.chars().count()>1000||!safe(&body){return Err(laravel::abort(400))}
 db::query!("INSERT INTO mcp_notes VALUES({org},{event},{body}) ON CONFLICT(org,event) DO UPDATE SET body=excluded.body").insert().await?;
 Ok(Redirect::to(format!("/events/{event}/reviews")))
 }).await
}
const TOOLS: [(&str, &str); 9] = [
    ("get_current_user", "本人の表示名と団体内権限"),
    ("list_organizations", "この接続で選択した団体"),
    ("search_events", "行事を年度・名称・会場・日程で検索"),
    ("get_event", "行事の概要と準備状況"),
    ("list_tasks", "団体のタスク"),
    ("list_my_tasks", "本人の担当タスク"),
    ("get_operations_summary", "未完了・期限超過・未割当の集計"),
    ("get_attendance_summary", "参加回答の件数"),
    ("get_event_handover", "AI共有用の申し送り"),
];
fn tools(write: bool) -> Vec<Value> {
    let mut tools: Vec<Value> =
    TOOLS.iter().map(|&(name,description)|{
 let mut schema=json!({"type":"object","properties":{},"additionalProperties":false});
 match name{
 "get_event"|"get_attendance_summary"|"get_event_handover"=>{schema["properties"]=json!({"event":{"type":"string"}});schema["required"]=json!(["event"]);},
 "list_tasks"|"list_my_tasks"=>schema["properties"]=json!({"event":{"type":"string"}}),
 "search_events"=>schema["properties"]=json!({"year":{"type":"integer"},"q":{"type":"string"},"from":{"type":"string"},"to":{"type":"string"}}),
 _=>()
 }
 json!({"name":name,"description":description,"inputSchema":schema,"annotations":{"readOnlyHint":true}})
 }).collect();
    if write {
        tools.extend(proposal::tools());
    }
    tools
}
#[derive(db::FromRow)]
struct Summary {
    id: String,
    title: String,
    day: Option<String>,
    location: Option<String>,
    year: i32,
    status: String,
}
impl Summary {
    fn value(self) -> Value {
        json!({"event":self.id,"title":clean(&self.title),"day":self.day,"location":self.location.as_deref().map(clean),"year":self.year,"status":self.status})
    }
}
#[derive(db::FromRow)]
struct Work {
    event: String,
    id: String,
    title: String,
    due: Option<String>,
    state: String,
    leader: Option<String>,
    assistant: Option<String>,
}
#[derive(db::FromRow, Serialize)]
struct Counts {
    attendance: String,
    total: i64,
}
#[derive(db::FromRow, Serialize)]
struct Progress {
    total: i64,
    remaining: i64,
    overdue: i64,
    unassigned: i64,
}
async fn call(s: &Scope, name: &str, a: &Value) -> laravel::Result<Value> {
    let uid = s.uid;
    let org = s.org;
    let id = a["event"].as_str().unwrap_or("");
    let event = if id.is_empty() {
        None
    } else {
        Some(events::find(org, id).await?.or_abort(404)?)
    };
    match name {
        "get_current_user" => {
            let n: String = db::query!("SELECT name FROM users WHERE id={uid}")
                .scalar()
                .await?
                .or_abort(404)?;
            Ok(json!({"name":clean(&n),"role":s.role}))
        }
        "list_organizations" => Ok(json!([{"org":org,"name":clean(&s.name)}])),
        "search_events" => {
            let year = a["year"].as_i64().unwrap_or(0);
            let q = a["q"].as_str().unwrap_or("");
            let from = a["from"].as_str().unwrap_or("");
            let to = a["to"].as_str().unwrap_or("");
            let rows:Vec<Summary>=db::query!("SELECT id,title,day,location,year,status FROM event_details WHERE org={org} AND ({year}=0 OR year={year}) AND (instr(title,{q}) OR instr(location,{q})) AND ({from}='' OR day>={from}) AND ({to}='' OR day<={to}) ORDER BY day,id LIMIT 200").select_as().await?;
            Ok(Value::Array(rows.into_iter().map(Summary::value).collect()))
        }
        "list_tasks" | "list_my_tasks" => {
            let mine = name == "list_my_tasks";
            if !mine && s.role == "viewer" && event.is_none() {
                return Err(laravel::abort(403));
            }
            let rows:Vec<Work>=db::query!("SELECT t.event,t.id,t.title,t.due,t.state,l.name leader,b.name assistant FROM tasks t LEFT JOIN users l ON l.id=t.leader LEFT JOIN users b ON b.id=t.assistant WHERE t.org={org} AND ({id}='' OR t.event={id}) AND (NOT {mine} OR t.leader={uid} OR t.assistant={uid}) ORDER BY t.due,t.id LIMIT 200").select_as().await?;
            Ok(Value::Array(rows.into_iter().map(|t|json!({"event":t.event,"task":t.id,"title":clean(&t.title),"due":t.due,"state":t.state,"leader":t.leader.as_deref().map(clean),"assistant":t.assistant.as_deref().map(clean)})).collect()))
        }
        "get_event" | "get_operations_summary" => {
            if name == "get_event" && event.is_none()
                || name == "get_operations_summary" && s.role == "viewer"
            {
                return Err(laravel::abort(403));
            }
            let p:Progress=db::query!("SELECT count(*) total,count(*) FILTER(WHERE state!='完了') remaining,count(*) FILTER(WHERE state!='完了' AND due<date('now','+9 hours')) overdue,count(*) FILTER(WHERE state!='完了' AND leader IS NULL) unassigned FROM tasks WHERE org={org} AND ({id}='' OR event={id})").select_one_as().await?.or_abort(404)?;
            if let Some(e) = event {
                Ok(
                    json!({"event":e.id,"title":clean(&e.title),"day":e.day,"starts_at":e.starts_at,"location":e.location.as_deref().map(clean),"progress":p}),
                )
            } else {
                Ok(json!(p))
            }
        }
        "get_event_handover" if event.is_some() && s.role != "viewer" => {
            let body: Option<String> =
                db::query!("SELECT body FROM mcp_notes WHERE org={org} AND event={id}")
                    .scalar()
                    .await?;
            Ok(json!({"summary":body.as_deref().map(clean)}))
        }
        "get_attendance_summary" if event.is_some_and(|e| e.can_edit(org, uid, &s.role)) => {
            let counts:Vec<Counts>=db::query!("SELECT attendance,count(*) total FROM participants WHERE org={org} AND event={id} GROUP BY attendance").select_as().await?;
            Ok(json!(counts))
        }
        _ => Err(laravel::abort(403)),
    }
}
fn fail(id: &Value, code: i32, message: &str) -> Response {
    reply(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}}))
}
pub(super) async fn handle(req: Request) -> laravel::Result<Response> {
    let i = issuer()?;
    if req.header("origin").is_some_and(|v| v != i) {
        return Err(laravel::abort(403));
    }
    let Some((s, grant)) = access(&req, &i).await? else {
        return Ok(reply(json!({"error":"invalid_token"}))
            .with_status(401)
            .with_header(
                "www-authenticate",
                format!(
                    "Bearer resource_metadata=\"{i}/.well-known/oauth-protected-resource/mcp\""
                ),
            ));
    };
    let Ok(v) = serde_json::from_slice::<Value>(req.content().or_abort(400)?) else {
        return Ok(fail(&Value::Null, -32700, "Parse error"));
    };
    let id = &v["id"];
    let p = &v["params"];
    if v["jsonrpc"] != "2.0" || !v["method"].is_string() {
        return Ok(fail(&Value::Null, -32600, "Invalid Request"));
    }
    if v.get("id").is_none() {
        return Ok("".into_response().with_status(202));
    }
    let write = grant.scope == "read propose" && s.role != "viewer";
    let result = match v["method"].as_str().unwrap() {
        "initialize" => {
            let version = p["protocolVersion"]
                .as_str()
                .filter(|v| matches!(*v, "2025-03-26" | "2025-06-18"))
                .unwrap_or("2025-11-25");
            json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"renge","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":tools(write)}),
        "tools/call" => {
            let name = p["name"].as_str().unwrap_or("");
            let Some(tool) = tools(write).into_iter().find(|t| t["name"] == name) else {
                return Ok(fail(id, -32602, "Unknown tool"));
            };
            let args = p.get("arguments").cloned().unwrap_or(json!({}));
            let properties = &tool["inputSchema"]["properties"];
            if !args.as_object().is_some_and(|obj| {
                obj.iter()
                    .all(|(k, v)| match properties[k]["type"].as_str() {
                        Some("string") => v.is_string(),
                        Some("integer") => v.is_i64(),
                        Some("array") => v.is_array(),
                        _ => false,
                    })
            }) {
                return Ok(fail(id, -32602, "Invalid arguments"));
            }
            let outcome = if write && name.starts_with("preview_") {
                proposal::create(&s, &grant.id, name, &args).await
            } else {
                call(&s, name, &args).await
            };
            match outcome {
                Ok(data) => json!({"content":[{"type":"text","text":data.to_string()}]}),
                Err(_) => {
                    json!({"isError":true,"content":[{"type":"text","text":"対象または権限を確認してください"}]})
                }
            }
        }
        _ => return Ok(fail(id, -32601, "Method not found")),
    };
    Ok(reply(json!({"jsonrpc":"2.0","id":id,"result":result})))
}
