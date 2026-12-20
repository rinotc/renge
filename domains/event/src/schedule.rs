use crate::calendar::tokyo;
use crate::calendar::{fiscal, shift};
use crate::event::{event_description::EventDescription, event_title::EventTitle};
use chrono::{NaiveDate, NaiveDateTime, TimeZone};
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
        n.status = "仮".into();
    } else if let Some(m) = n.month {
        let index = (m + 8) % 12 + months as i32;
        n.year += index / 12;
        n.month = Some((index + 3) % 12 + 1);
    } else {
        n.year += (months / 12) as i32;
        n.status = "未定".into();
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
    pub description: Option<String>,
    pub location: Option<String>,
    pub starts_at: Option<String>,
    pub day: Option<String>,
    pub time: Option<String>,
    pub year: Option<i32>,
    pub owner: Option<u64>,
    pub status: Option<String>,
    pub month: Option<i32>,
    pub end_day: Option<String>,
    pub external: Option<String>,
    pub internal: Option<String>,
    pub payment: Option<String>,
    pub publication: Option<String>,
    pub kind: Option<String>,
    pub note: Option<String>,
}

impl EventDraft {
    pub fn build(self, org: i64, uid: u64, id: String) -> Result<Event, InvalidSchedule> {
        let status = self.status.unwrap_or("確定".into());
        let kind = self.kind.unwrap_or("通常".into());
        let mut day = self.day;
        let mut time = self.time;
        if let Some(dt) = self.starts_at {
            let t = NaiveDateTime::parse_from_str(&dt, "%Y-%m-%dT%H:%M")
                .map_err(|_| InvalidSchedule)?;
            day = Some(t.date().to_string());
            time = Some(t.format("%H:%M").to_string());
        }
        let start = day.as_deref().map(date).transpose()?;
        let year = start.map(fiscal).or(self.year).ok_or(InvalidSchedule)?;
        let starts_at = match (start, time) {
            (Some(d), Some(t)) => {
                let tm =
                    chrono::NaiveTime::parse_from_str(&t, "%H:%M").map_err(|_| InvalidSchedule)?;
                Some(
                    tokyo()
                        .from_local_datetime(&d.and_time(tm))
                        .unwrap()
                        .to_rfc3339(),
                )
            }
            (None, Some(_)) => return Err(InvalidSchedule),
            _ => None,
        };
        for d in [
            &self.external,
            &self.internal,
            &self.payment,
            &self.publication,
        ]
        .into_iter()
        .flatten()
        {
            date(d)?;
        }
        let valid = match status.as_str() {
            "確定" | "仮" => start.is_some() && self.month.is_none(),
            "未定" => start.is_none() && self.month.is_none(),
            "月のみ" => start.is_none() && matches!(self.month, Some(1..=12)),
            "中止" => self.month.is_none(),
            _ => false,
        };
        if !valid
            || !(1900..=2200).contains(&year)
            || !matches!(kind.as_str(), "通常" | "単発" | "雛形")
            || self
                .end_day
                .as_deref()
                .map(date)
                .transpose()?
                .is_some_and(|d| start.is_none_or(|a| a > d))
            || EventTitle::try_new(self.title.clone()).is_err()
            || self
                .description
                .as_ref()
                .is_some_and(|d| EventDescription::try_new(d.clone()).is_err())
        {
            return Err(InvalidSchedule);
        }
        let owner = Some(self.owner.unwrap_or(uid));

        Ok(Event {
            org,
            id,
            title: self.title,
            description: self.description,
            location: self.location,
            starts_at,
            day,
            year,
            owner,
            month: self.month,
            end_day: self.end_day,
            external: self.external,
            internal: self.internal,
            payment: self.payment,
            publication: self.publication,
            status,
            kind,
            note: self.note,
            source: None,
        })
    }
}
