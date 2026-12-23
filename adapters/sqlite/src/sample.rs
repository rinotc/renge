use domains_event::calendar::deadline;
use laravel::db;
use uuid::Uuid;
pub async fn seed(org: i64, uid: u64, staff: u64, year: i32) -> laravel::Result<()> {
    db::query!("INSERT INTO memberships VALUES({org},{uid},'admin',1),({org},{staff},'staff',1)")
        .insert()
        .await?;
    db::query!("INSERT INTO roles VALUES({org},{year},'事務局',{staff},{uid})")
        .insert()
        .await?;
    for (title, when, kind) in [
        ("総会", "04-18", "通常"),
        ("夏季合宿", "08-01", "通常"),
        ("中央区大会", "10-11", "通常"),
        ("第5ブロック活動", "12-18", "通常"),
        ("リーダーズスクール", "", "通常"),
        ("周年祝賀会", "11-23", "単発"),
    ] {
        let id = Uuid::new_v4().to_string();
        let day = (!when.is_empty()).then(|| format!("{year}-{when}"));
        let month = day.is_none().then_some(2i32);
        let status = if month.is_some() { "月のみ" } else { "仮" };
        let mut fields = domains_event::fields::catalog();
        let values = [
            ("day", day.clone()),
            ("month", month.map(|m| m.to_string())),
            ("status", Some(status.into())),
            ("owner", Some(staff.to_string())),
            ("note", Some("開発用の架空データです".into())),
        ];
        fields.retain_mut(|field| {
            if let Some((_, Some(value))) = values
                .iter()
                .find(|(key, _)| field.key.as_deref() == Some(*key))
            {
                field.values = vec![value.clone()];
                true
            } else {
                false
            }
        });
        let event = domains_event::schedule::EventDraft {
            title: title.into(),
            kind: kind.into(),
            year,
            fields,
        }
        .build(org, id.clone())
        .map_err(|_| laravel::abort(400))?;
        crate::events::save(&event, true).await?;
        let due = deadline(day.as_deref(), -14);
        db::query!("INSERT INTO tasks(org,event,id,title,role,leader,assistant,anchor,offset_days,due,state,steps) VALUES({org},{id},'venue','会場確認','事務局',{staff},{uid},'開催日',-14,{due},'未着手','施設に利用時間と定員を確認して記録する')").insert().await?;
    }
    Ok(())
}
