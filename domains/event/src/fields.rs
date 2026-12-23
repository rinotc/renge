use crate::schedule::{InvalidSchedule, date};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    User,
    Text,
    MultilineText,
    Date,
    Time,
    Single,
    Multi,
}

impl Kind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Text => "text",
            Self::MultilineText => "multiline_text",
            Self::Date => "date",
            Self::Time => "time",
            Self::Single => "single",
            Self::Multi => "multi",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        [
            Self::User,
            Self::Text,
            Self::MultilineText,
            Self::Date,
            Self::Time,
            Self::Single,
            Self::Multi,
        ]
        .into_iter()
        .find(|kind| kind.as_str() == value)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Field {
    #[serde(default)]
    pub key: Option<String>,
    pub label: String,
    pub kind: Kind,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub values: Vec<String>,
}

#[derive(Serialize)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub fields: Vec<Field>,
}

pub fn catalog() -> Vec<Field> {
    use Kind::*;
    [
        ("owner", "行事責任者", User, ""),
        (
            "status",
            "日程ステータス",
            Single,
            "確定 仮 月のみ 未定 中止",
        ),
        ("month", "開催月", Single, "1 2 3 4 5 6 7 8 9 10 11 12"),
        ("day", "開催日", Date, ""),
        ("time", "開始時刻（日本時間）", Time, ""),
        ("end_day", "終了日", Date, ""),
        ("location", "会場", Text, ""),
        ("description", "内容", MultilineText, ""),
        ("external", "外部締切", Date, ""),
        ("internal", "内部締切", Date, ""),
        ("payment", "支払期限", Date, ""),
        ("publication", "要項公開日", Date, ""),
        ("note", "次回への申し送り", MultilineText, ""),
    ]
    .into_iter()
    .map(|(key, label, kind, options)| Field {
        key: Some(key.into()),
        label: label.into(),
        kind,
        options: options.split_whitespace().map(String::from).collect(),
        values: vec![],
    })
    .collect()
}

pub fn defaults() -> Vec<Template> {
    let all = catalog();
    [
        ("basic", "基本", "owner day time location description"),
        ("meeting", "会議", "day time location description note"),
        ("full", "大会・合宿", "*"),
        ("blank", "行事名のみ", ""),
    ]
    .into_iter()
    .map(|(id, name, keys)| Template {
        id: id.into(),
        name: name.into(),
        fields: all
            .iter()
            .filter(|f| keys == "*" || keys.split_whitespace().any(|k| Some(k) == f.key.as_deref()))
            .cloned()
            .collect(),
    })
    .collect()
}

fn unique(items: &[String]) -> bool {
    items.iter().collect::<HashSet<_>>().len() == items.len()
}

pub fn validate(fields: &[Field], template: bool) -> Result<(), InvalidSchedule> {
    let mut labels = HashSet::from(["行事名", "年度", "種別"]);
    let mut keys = HashSet::new();
    let all = catalog();
    if fields.len() > 64 {
        return Err(InvalidSchedule);
    }
    for f in fields {
        let choice = matches!(f.kind, Kind::Single | Kind::Multi);
        if f.label.trim().is_empty()
            || f.label.trim() != f.label
            || f.label.chars().count() > 80
            || f.label.contains(['\r', '\n'])
            || !labels.insert(&f.label)
            || choice == f.options.is_empty()
            || f.options.len() > 64
            || !unique(&f.options)
            || f.options.iter().any(|o| {
                o.trim().is_empty()
                    || o.trim() != o
                    || o.contains(['\n', '\r'])
                    || o.chars().count() > 100
            })
            || (template && !f.values.is_empty())
            || (f.kind != Kind::Multi && f.values.len() > 1)
            || !unique(&f.values)
        {
            return Err(InvalidSchedule);
        }
        if let Some(key) = &f.key {
            let def = all.iter().find(|d| d.key == f.key).ok_or(InvalidSchedule)?;
            if !keys.insert(key) || f.kind != def.kind || f.options != def.options {
                return Err(InvalidSchedule);
            }
        }
        for v in &f.values {
            let valid = match f.kind {
                Kind::User => v
                    .parse::<u64>()
                    .is_ok_and(|id| id > 0 && id.to_string() == *v),
                Kind::Text => !v.contains(['\r', '\n']) && v.chars().count() <= 255,
                Kind::MultilineText => v.chars().count() <= 10000,
                Kind::Date => v.len() == 10 && date(v).is_ok(),
                Kind::Time => chrono::NaiveTime::parse_from_str(v, "%H:%M")
                    .is_ok_and(|t| t.format("%H:%M").to_string() == *v),
                Kind::Single | Kind::Multi => f.options.contains(v),
            };
            if !valid || v.trim().is_empty() {
                return Err(InvalidSchedule);
            }
        }
    }
    Ok(())
}

pub fn users(fields: &[Field]) -> impl Iterator<Item = u64> + '_ {
    fields
        .iter()
        .filter(|f| f.kind == Kind::User)
        .flat_map(|f| &f.values)
        .filter_map(|v| v.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_and_invalid_inputs() {
        for preset in defaults() {
            validate(&preset.fields, true).unwrap();
        }
        let all = catalog();
        for (key, value) in [
            ("owner", "abc"),
            ("time", "25:01"),
            ("day", "2027-02-29"),
            ("status", "独自"),
            ("location", "改\n行"),
        ] {
            let mut f = all
                .iter()
                .find(|f| f.key.as_deref() == Some(key))
                .unwrap()
                .clone();
            f.values.push(value.into());
            assert!(validate(&[f], false).is_err());
        }
        let mut f = all[0].clone();
        f.values = vec!["1".into()];
        assert!(validate(&[f.clone()], true).is_err());
        let mut renamed = f.clone();
        renamed.label = "別名".into();
        assert!(validate(&[f.clone(), renamed], false).is_err());
        f.kind = Kind::Text;
        assert!(validate(&[f], false).is_err());
    }

    #[test]
    fn multi_choice_requires_unique_known_options() {
        let mut f = Field {
            key: None,
            kind: Kind::Multi,
            label: "道具".into(),
            options: vec!["紙".into(), "筆".into()],
            values: vec![],
        };
        for values in [vec!["紙", "紙"], vec!["水"]] {
            f.values = values.into_iter().map(String::from).collect();
            assert!(validate(std::slice::from_ref(&f), false).is_err());
        }
        f.values = f.options.clone();
        validate(&[f], false).unwrap();
    }
}
