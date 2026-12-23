use crate::calendar::tokyo;
use crate::calendar::{fiscal, shift};
use crate::{
    event::event_title::EventTitle,
    fields::{self, Field, Kind},
};
use chrono::{NaiveDate, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Event {
    pub org: i64,
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub day: Option<String>,
    pub owner: Option<u64>,
    pub status: String,
    pub year: i32,
    pub starts_at: Option<String>,
    pub month: Option<i32>,
    pub end_day: Option<String>,
    pub external: Option<String>,
    pub internal: Option<String>,
    pub payment: Option<String>,
    pub publication: Option<String>,
    pub kind: String,
    pub note: Option<String>,
    pub fields: Vec<Field>,
    pub source: Option<String>,
}
impl Event {
    pub fn can_edit(&self, org: i64, uid: u64, role: &str) -> bool {
        self.org == org && (role == "admin" || (role == "staff" && self.owner == Some(uid)))
    }
    pub fn base(&self, anchor: &str) -> Option<&str> {
        match anchor {
            "開催日" => &self.day,
            "外部締切" => &self.external,
            "内部締切" => &self.internal,
            "支払期限" => &self.payment,
            "要項公開日" => &self.publication,
            _ => return None,
        }
        .as_deref()
    }
}
pub fn roll(e: &Event, months: u32) -> Event {
    let mut n = e.clone();
    n.source = Some(e.id.clone());
    n.id = Uuid::new_v4().to_string();
    n.owner = None;
    n.kind = "通常".into();
    for d in [
        &mut n.day,
        &mut n.end_day,
        &mut n.external,
        &mut n.internal,
        &mut n.payment,
        &mut n.publication,
    ] {
        *d = shift(d.as_deref(), months);
    }
    n.starts_at = None;
    if let Some(day) = &n.day {
        n.year = fiscal(day.parse().unwrap());
        n.status = if n.fields.iter().any(|f| f.key.as_deref() == Some("status")) {
            "仮"
        } else {
            "確定"
        }
        .into();
    } else if let Some(m) = n.month {
        let index = (m + 8) % 12 + months as i32;
        n.year += index / 12;
        n.month = Some((index + 3) % 12 + 1);
    } else {
        n.year += (months / 12) as i32;
        n.status = "未定".into();
    }
    for f in &mut n.fields {
        match f.kind {
            Kind::Date => {
                f.values = shift(f.values.first().map(String::as_str), months)
                    .into_iter()
                    .collect()
            }
            Kind::User => f.values.clear(),
            _ => match f.key.as_deref() {
                Some("time") => f.values.clear(),
                Some("status") => f.values = vec![n.status.clone()],
                Some("month") => f.values = n.month.map(|m| m.to_string()).into_iter().collect(),
                _ => {}
            },
        }
    }
    n
}

pub fn window(e: &Event, now: chrono::NaiveDate) -> (Option<String>, bool) {
    let deadline = e.internal.clone().or(e.external.clone()).or(e.day.clone());
    let now = now.to_string();
    let open = e.status != "中止"
        && e.kind != "雛形"
        && deadline.as_ref().is_none_or(|d| d >= &now)
        && e.day.as_ref().is_none_or(|d| d >= &now);
    (deadline, open)
}

#[derive(Debug)]
pub struct InvalidSchedule;

pub fn date(value: &str) -> Result<NaiveDate, InvalidSchedule> {
    value
        .parse::<NaiveDate>()
        .ok()
        .filter(|d| d.to_string() == value)
        .ok_or(InvalidSchedule)
}
pub struct EventDraft {
    pub title: String,
    pub kind: String,
    pub year: i32,
    pub fields: Vec<Field>,
}

impl EventDraft {
    // Only explicitly linked fields feed schedule, search and permissions.
    pub fn build(self, org: i64, id: String) -> Result<Event, InvalidSchedule> {
        fields::validate(&self.fields, false)?;
        let get = |key: &str| {
            self.fields
                .iter()
                .find(|f| f.key.as_deref() == Some(key))
                .and_then(|f| f.values.first())
                .cloned()
        };
        let day = get("day");
        let start = day.as_deref().map(date).transpose()?;
        let year = start.map(fiscal).unwrap_or(self.year);
        let month = get("month").and_then(|m| m.parse().ok());
        let status = get("status").unwrap_or_else(|| {
            if start.is_some() {
                "確定"
            } else if month.is_some() {
                "月のみ"
            } else {
                "未定"
            }
            .into()
        });
        let end_day = get("end_day");
        if !(1900..=2200).contains(&year)
            || self.title.trim().is_empty()
            || EventTitle::try_new(self.title.clone()).is_err()
            || !matches!(self.kind.as_str(), "通常" | "単発" | "雛形")
            || start.is_some() && month.is_some()
            || status == "月のみ" && month.is_none()
            || status == "未定" && (start.is_some() || month.is_some())
            || matches!(status.as_str(), "確定" | "仮") && start.is_none()
            || matches!((&day,&end_day),(Some(a),Some(b)) if a>b)
        {
            return Err(InvalidSchedule);
        }
        let starts_at = match (start, get("time")) {
            (Some(d), Some(t)) => Some(
                tokyo()
                    .from_local_datetime(&d.and_time(
                        NaiveTime::parse_from_str(&t, "%H:%M").map_err(|_| InvalidSchedule)?,
                    ))
                    .unwrap()
                    .to_rfc3339(),
            ),
            _ => None,
        };
        Ok(Event {
            org,
            id,
            title: self.title,
            kind: self.kind,
            year,
            day,
            starts_at,
            month,
            status,
            end_day,
            owner: get("owner").and_then(|v| v.parse().ok()),
            description: get("description"),
            location: get("location"),
            note: get("note"),
            external: get("external"),
            internal: get("internal"),
            payment: get("payment"),
            publication: get("publication"),
            fields: self.fields,
            source: None,
        })
    }
}
