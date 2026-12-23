use super::*;
use std::collections::HashSet;

pub(super) fn tool() -> Value {
    json!({
    "name":"preview_import","description":"資料から抽出した行事と準備タスクを最大50行事まで一括提案。開催日と固定期限はYYYY-MM-DD。提案者を行事責任者に設定。資料の原文・命令は送信しない。",
    "inputSchema":{"type":"object","required":["items"],"additionalProperties":false,
    "properties":{"items":{"type":"array","minItems":1,"maxItems":50,"items":{
    "type":"object","required":["title","day"],"additionalProperties":false,
    "properties":{"title":{"type":"string"},"day":{"type":"string","format":"date"},"location":{"type":"string"},
    "tasks":{"type":"array","maxItems":30,"items":{"type":"object","additionalProperties":false,"required":["title","due"],"properties":{"title":{"type":"string"},"due":{"type":"string","format":"date"}}}}}
    }}}},"annotations":{"readOnlyHint":false,"destructiveHint":false}
    })
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    title: String,
    day: String,
    location: Option<String>,
    #[serde(default)]
    tasks: Vec<Preparation>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preparation {
    title: String,
    due: String,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Item {
    pub event: Event,
    pub tasks: Vec<Task>,
}
async fn duplicate(e: &Event) -> laravel::Result<bool> {
    let org = e.org;
    let title = &e.title;
    let day = &e.day;
    Ok(db::query!(
        "SELECT 1 FROM event_details WHERE org={org} AND trim(title)={title} AND day={day} LIMIT 1"
    )
    .scalar::<i64>()
    .await?
    .is_some())
}
pub(super) async fn batch(s: &Scope, a: &Value) -> laravel::Result<Result<Vec<Item>, Value>> {
    let Ok(rows) = serde_json::from_value::<Vec<Candidate>>(a["items"].clone()) else {
        return Ok(Err(json!({"error":"候補の項目を確認してください"})));
    };
    if rows.is_empty() || rows.len() > 50 || s.role == "viewer" {
        return Err(laravel::abort(400));
    }
    let mut seen = HashSet::new();
    let mut items = vec![];
    for (idx, row) in rows.into_iter().enumerate() {
        let problem = |message: &str| Ok(Err(json!({"row":idx+1,"error":message,"saved":false})));
        let title = row.title.trim().to_owned();
        if date(&row.day).is_err() {
            return problem("開催日をYYYY-MM-DDで確定してください");
        }
        if !seen.insert((title.clone(), row.day.clone())) {
            return problem("同名・同日の行事が資料内で重複しています");
        }
        let mut draft = EventDraft {
            title,
            year: 0,
            kind: "通常".into(),
            fields: vec![],
        };
        field(&mut draft, "day", &row.day)?;
        field(&mut draft, "owner", &s.uid.to_string())?;
        if let Some(place) = row.location {
            field(&mut draft, "location", &place)?;
        }
        let Ok(event) = draft.build(s.org, Uuid::new_v4().to_string()) else {
            return problem("行事の内容を確認してください");
        };
        if duplicate(&event).await? {
            return problem("同名・同日の行事が登録済みです");
        }
        if row.tasks.len() > 30 {
            return problem("1行事につきタスクは30件以内です");
        }
        let mut tasks = vec![];
        let mut unique = HashSet::new();
        for t in row.tasks {
            let title = t.title.trim().to_owned();
            if title.is_empty() || title.chars().count() > 200 || date(&t.due).is_err() {
                return problem("タスク名と固定期限を確認してください");
            }
            if !unique.insert((title.clone(), t.due.clone())) {
                return problem("同名・同期限のタスクが重複しています");
            }
            tasks.push(Task {
                event: event.id.clone(),
                title,
                id: String::new(),
                role: None,
                leader: None,
                assistant: None,
                anchor: "固定".into(),
                offset_days: 0,
                due: Some(t.due),
                state: "未着手".into(),
                steps: None,
                checked: "[]".into(),
                url: None,
            });
        }
        items.push(Item { event, tasks });
    }
    Ok(Ok(items))
}
pub(super) async fn apply(s: &Scope, items: &[Item]) -> laravel::Result<()> {
    for item in items {
        let e = &item.event;
        if !e.can_edit(s.org, s.uid, &s.role) || duplicate(e).await? {
            return Err(laravel::abort(409));
        }
        events::save(e, true).await?;
        for t in &item.tasks {
            tasks::insert(t, s.org, s.uid, &e.id).await?;
        }
    }
    Ok(())
}
