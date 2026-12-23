use domains_event::{
    fields::{Field, Kind, Template},
    schedule::Event,
};
use laravel::db;

struct EventRow(Event);

impl db::FromRow for EventRow {
    fn from_row(row: &db::Row) -> laravel::Result<Self> {
        let event = Event {
            fields: vec![],
            org: row.try_get("org")?,
            id: row.try_get("id")?,
            title: row.try_get("title")?,
            description: row.try_get("description")?,
            location: row.try_get("location")?,
            day: row.try_get("day")?,
            owner: row.try_get("owner")?,
            status: row.try_get("status")?,
            year: row.try_get("year")?,
            starts_at: row.try_get("starts_at")?,
            month: row.try_get("month")?,
            end_day: row.try_get("end_day")?,
            external: row.try_get("external")?,
            internal: row.try_get("internal")?,
            payment: row.try_get("payment")?,
            publication: row.try_get("publication")?,
            kind: row.try_get("kind")?,
            note: row.try_get("note")?,
            source: row.try_get("source")?,
        };
        Ok(Self(event))
    }
}
pub async fn save(event: &Event, new: bool) -> laravel::Result<()> {
    let Event {
        org,
        id,
        title,
        year,
        kind,
        source,
        fields,
        ..
    } = event;
    if new {
        db::query!("INSERT INTO events(org,id,title,year,kind,source) VALUES({org},{id},{title},{year},{kind},{source})").insert().await?;
    } else {
        db::query!(
            "UPDATE events SET title={title},year={year},kind={kind} WHERE org={org} AND id={id}"
        )
        .update()
        .await?;
        db::query!("DELETE FROM event_fields WHERE org={org} AND event={id}")
            .delete()
            .await?;
    }
    for (position, field) in fields.iter().enumerate() {
        let position = position as i64;
        let Field {
            key,
            label,
            kind,
            options,
            values,
        } = field;
        let kind_name = kind.as_str();
        db::query!("INSERT INTO event_fields(org,event,position,key,label,kind) VALUES({org},{id},{position},{key},{label},{kind_name})").insert().await?;
        for (index, option) in options.iter().enumerate() {
            let index = index as i64;
            db::query!("INSERT INTO event_field_options(org,event,field,position,label) VALUES({org},{id},{position},{index},{option})").insert().await?;
        }
        for (index, item) in values.iter().enumerate() {
            let index = index as i64;
            match kind {
                Kind::User => {
                    let uid = item.parse::<u64>().map_err(|_| laravel::abort(400))?;
                    db::query!("INSERT INTO event_field_user_values(org,event,field,uid) VALUES({org},{id},{position},{uid})").insert().await?;
                }
                Kind::Text => {
                    db::query!("INSERT INTO event_field_text_values(org,event,field,value) VALUES({org},{id},{position},{item})").insert().await?;
                }
                Kind::MultilineText => {
                    db::query!("INSERT INTO event_field_multiline_text_values(org,event,field,value) VALUES({org},{id},{position},{item})").insert().await?;
                }
                Kind::Date => {
                    db::query!("INSERT INTO event_field_date_values(org,event,field,value) VALUES({org},{id},{position},{item})").insert().await?;
                }
                Kind::Time => {
                    db::query!("INSERT INTO event_field_time_values(org,event,field,value) VALUES({org},{id},{position},{item})").insert().await?;
                }
                Kind::Single | Kind::Multi => {
                    let option_position = options
                        .iter()
                        .position(|option| option == item)
                        .ok_or_else(|| laravel::abort(400))?
                        as i64;
                    match kind {
                        Kind::Single => {
                            db::query!("INSERT INTO event_field_single_values(org,event,field,option_position) VALUES({org},{id},{position},{option_position})").insert().await?;
                        }
                        _ => {
                            db::query!("INSERT INTO event_field_multi_values(org,event,field,position,option_position) VALUES({org},{id},{position},{index},{option_position})").insert().await?;
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

struct FieldRow {
    position: i64,
    field: Field,
}
impl db::FromRow for FieldRow {
    fn from_row(row: &db::Row) -> laravel::Result<Self> {
        let kind: String = row.try_get("kind")?;
        Ok(Self {
            position: row.try_get("position")?,
            field: Field {
                kind: Kind::parse(&kind).ok_or_else(|| laravel::abort(500))?,
                key: row.try_get("key")?,
                label: row.try_get("label")?,
                options: vec![],
                values: vec![],
            },
        })
    }
}

#[derive(db::FromRow)]
struct FieldValue {
    field: i64,
    label: String,
}

async fn hydrate(mut e: Event) -> laravel::Result<Event> {
    let org = e.org;
    let id = &e.id;
    let mut rows=db::query!("SELECT position,key,label,kind FROM event_fields WHERE org={org} AND event={id} ORDER BY position").select_as::<FieldRow>().await?;
    let options=db::query!("SELECT field,label FROM event_field_options WHERE org={org} AND event={id} ORDER BY field,position").select_as::<FieldValue>().await?;
    let values=db::query!("SELECT field,value AS label FROM event_field_values WHERE org={org} AND event={id} ORDER BY field,position").select_as::<FieldValue>().await?;
    for row in &mut rows {
        row.field.options = options
            .iter()
            .filter(|v| v.field == row.position)
            .map(|v| v.label.clone())
            .collect();
        row.field.values = values
            .iter()
            .filter(|v| v.field == row.position)
            .map(|v| v.label.clone())
            .collect();
    }
    e.fields = rows.into_iter().map(|row| row.field).collect();
    Ok(e)
}
async fn hydrate_all(rows: Vec<EventRow>) -> laravel::Result<Vec<Event>> {
    let mut events = Vec::with_capacity(rows.len());
    for row in rows {
        events.push(hydrate(row.0).await?);
    }
    Ok(events)
}
pub async fn search(org: i64, year: i32, status: &str, q: &str) -> laravel::Result<Vec<Event>> {
    let events=db::query!("SELECT * FROM event_details WHERE org={org} AND year={year} AND ({status}='' OR status={status}) AND (instr(title,{q}) OR instr(coalesce(location,''),{q})) ORDER BY coalesce(day,CASE WHEN month IS NOT NULL THEN printf('%04d-%02d',year+(month<4),month) ELSE '9999' END),title").select_as::<EventRow>().await?;
    hydrate_all(events).await
}

pub async fn find(org: i64, id: &str) -> laravel::Result<Option<Event>> {
    match db::query!("SELECT * FROM event_details WHERE org={org} AND id={id}")
        .select_one_as::<EventRow>()
        .await?
    {
        Some(row) => Ok(Some(hydrate(row.0).await?)),
        None => Ok(None),
    }
}

pub async fn upcoming(org: i64, today: &str) -> laravel::Result<Vec<Event>> {
    let rows=db::query!("SELECT * FROM event_details WHERE org={org} AND kind!='雛形' AND status!='中止' AND (day IS NULL OR day>={today}) AND coalesce(internal,external,day)>={today}").select_as::<EventRow>().await?;
    hydrate_all(rows).await
}
pub async fn delete(org: i64, id: &str) -> laravel::Result<()> {
    db::query!("DELETE FROM events WHERE org={org} AND id={id}")
        .delete()
        .await?;
    Ok(())
}

#[derive(db::FromRow)]
struct TemplateRow {
    id: String,
    name: String,
}
pub async fn templates(org: i64) -> laravel::Result<Vec<Template>> {
    let rows = db::query!("SELECT id,name FROM event_templates WHERE org={org} ORDER BY name")
        .select_as::<TemplateRow>()
        .await?;
    let mut templates = vec![];
    for TemplateRow { id, name } in rows {
        let rows=db::query!("SELECT position,key,label,kind FROM event_template_fields WHERE org={org} AND template={id} ORDER BY position").select_as::<FieldRow>().await?;
        let options=db::query!("SELECT field,label FROM event_template_field_options WHERE org={org} AND template={id} ORDER BY field,position").select_as::<FieldValue>().await?;
        let fields = rows
            .into_iter()
            .map(|mut row| {
                row.field.options = options
                    .iter()
                    .filter(|v| v.field == row.position)
                    .map(|v| v.label.clone())
                    .collect();
                row.field
            })
            .collect();
        templates.push(Template { id, name, fields });
    }
    Ok(templates)
}
pub async fn save_template(org: i64, template: Template, new: bool) -> laravel::Result<()> {
    let Template { id, name, fields } = template;
    if db::query!("SELECT id FROM event_templates WHERE org={org} AND name={name} AND id!={id}")
        .scalar::<String>()
        .await?
        .is_some()
    {
        return Err(laravel::abort(409));
    }
    if new {
        db::query!("INSERT INTO event_templates(org,id,name) VALUES({org},{id},{name})")
            .insert()
            .await?;
    } else {
        if db::query!("UPDATE event_templates SET name={name} WHERE org={org} AND id={id}")
            .update()
            .await?
            == 0
        {
            return Err(laravel::abort(404));
        }
        db::query!("DELETE FROM event_template_fields WHERE org={org} AND template={id}")
            .delete()
            .await?;
    }
    for (position, field) in fields.iter().enumerate() {
        let position = position as i64;
        let Field {
            key,
            label,
            kind,
            options,
            ..
        } = field;
        let kind_name = kind.as_str();
        db::query!("INSERT INTO event_template_fields(org,template,position,key,label,kind) VALUES({org},{id},{position},{key},{label},{kind_name})").insert().await?;
        for (index, option) in options.iter().enumerate() {
            let index = index as i64;
            db::query!("INSERT INTO event_template_field_options(org,template,field,position,label) VALUES({org},{id},{position},{index},{option})").insert().await?;
        }
    }
    Ok(())
}
pub async fn delete_template(org: i64, id: &str) -> laravel::Result<()> {
    if db::query!("DELETE FROM event_templates WHERE org={org} AND id={id}")
        .delete()
        .await?
        == 0
    {
        return Err(laravel::abort(404));
    }
    Ok(())
}

#[derive(db::FromRow, serde::Serialize)]
pub struct Member {
    pub uid: u64,
    pub name: String,
    pub role: String,
}
pub async fn members(org: i64) -> laravel::Result<Vec<Member>> {
    db::query!("SELECT uid,name,role FROM memberships JOIN users ON users.id=uid WHERE org={org} AND active ORDER BY name").select_as().await
}
