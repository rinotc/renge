use domains_event::{calendar::tokyo, schedule::Event, task::Task};
use std::collections::HashMap;

type Checklist<'a> = HashMap<&'a str, Vec<(usize, &'a str, bool)>>;

pub fn checklist(tasks: &[Task]) -> Checklist<'_> {
    tasks
        .iter()
        .map(|t| {
            let checked: Vec<usize> = serde_json::from_str(&t.checked).unwrap_or_default();
            let lines = t
                .steps
                .as_deref()
                .unwrap_or_default()
                .lines()
                .enumerate()
                .map(|(i, line)| (i, line, checked.contains(&i)))
                .collect::<Vec<_>>();
            (t.id.as_str(), lines)
        })
        .collect()
}

pub fn start_time(e: &Event) -> Option<String> {
    e.starts_at
        .as_deref()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map(|t| t.with_timezone(&tokyo()).format("%H:%M").to_string())
}

#[derive(serde::Serialize)]
pub struct Reminder<'a> {
    event: &'a Event,
    task: Option<&'a Task>,
    due: Option<String>,
}

pub fn reminders<'a>(
    events: &'a [Event],
    tasks: &'a [Task],
    answers: &HashMap<String, String>,
    uid: u64,
    now: chrono::NaiveDate,
) -> Vec<Reminder<'a>> {
    let mut items = Vec::new();
    let by_id: HashMap<_, _> = events.iter().map(|e| (e.id.as_str(), e)).collect();
    for event in events {
        let (due, open) = domains_event::schedule::window(event, now);
        if open
            && !matches!(
                answers.get(&event.id).map(String::as_str),
                Some("attending" | "declined")
            )
        {
            items.push(Reminder {
                event,
                task: None,
                due,
            });
        }
    }
    for t in tasks {
        if t.state != "完了"
            && [t.leader, t.assistant].contains(&Some(uid))
            && let Some(event) = by_id.get(t.event.as_str())
        {
            items.push(Reminder {
                event,
                task: Some(t),
                due: t.due.clone(),
            });
        }
    }
    items.sort_by(|a, b| (a.due.is_none(), &a.due).cmp(&(b.due.is_none(), &b.due)));
    items
}
