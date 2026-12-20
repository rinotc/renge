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
