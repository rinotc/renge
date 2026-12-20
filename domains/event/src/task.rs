use crate::{
    calendar::{deadline, shift},
    schedule::Event,
};
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Task {
    pub event: String,
    pub id: String,
    pub title: String,
    pub role: Option<String>,
    pub leader: Option<u64>,
    pub assistant: Option<u64>,
    pub anchor: String,
    pub offset_days: i32,
    pub due: Option<String>,
    pub state: String,
    pub steps: Option<String>,
    pub checked: String,
    pub url: Option<String>,
}
#[derive(Serialize)]
pub struct Role {
    pub role: String,
    pub leader: Option<u64>,
    pub assistant: Option<u64>,
}
impl Task {
    pub fn roll(&mut self, e: &Event, roles: &[Role], months: u32) {
        let role = roles.iter().find(|r| Some(&r.role) == self.role.as_ref());
        self.leader = role.and_then(|r| r.leader);
        self.assistant = role.and_then(|r| r.assistant);
        self.state = "未着手".into();
        self.due = if self.anchor == "固定" {
            shift(self.due.as_deref(), months)
        } else {
            deadline(e.base(&self.anchor), self.offset_days)
        };
    }
}
