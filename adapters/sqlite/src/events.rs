use domains_event::schedule::Event;
use laravel::db;

struct EventRow(Event);

impl db::FromRow for EventRow {
    fn from_row(row: &db::Row) -> laravel::Result<Self> {
        Ok(Self(Event {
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
        }))
    }
}
pub async fn save(event: &Event, new: bool) -> laravel::Result<()> {
    let Event {
        org,
        id,
        title,
        description,
        location,
        day,
        owner,
        status,
        year,
        starts_at,
        month,
        end_day,
        external,
        internal,
        payment,
        publication,
        kind,
        note,
        source,
    } = event;
    if new {
        db::query!("INSERT INTO events(org,id,title,description,location,day,owner,status,year,starts_at,month,end_day,external,internal,payment,publication,kind,note,source) VALUES({org},{id},{title},{description},{location},{day},{owner},{status},{year},{starts_at},{month},{end_day},{external},{internal},{payment},{publication},{kind},{note},{source})").insert().await?;
    } else {
        db::query!("UPDATE events SET title={title},description={description},location={location},day={day},owner={owner},status={status},year={year},starts_at={starts_at},month={month},end_day={end_day},external={external},internal={internal},payment={payment},publication={publication},kind={kind},note={note} WHERE org={org} AND id={id}").update().await?;
    }
    Ok(())
}

pub async fn search(org: i64, year: i32, status: &str, q: &str) -> laravel::Result<Vec<Event>> {
    let events=db::query!("SELECT * FROM events WHERE org={org} AND year={year} AND ({status}='' OR status={status}) AND (instr(title,{q}) OR instr(coalesce(location,''),{q})) ORDER BY coalesce(day,CASE WHEN month IS NOT NULL THEN printf('%04d-%02d',year+(month<4),month) ELSE '9999' END),title").select_as::<EventRow>().await?;
    Ok(events.into_iter().map(|row| row.0).collect())
}

pub async fn find(org: i64, id: &str) -> laravel::Result<Option<Event>> {
    Ok(
        db::query!("SELECT * FROM events WHERE org={org} AND id={id}")
            .select_one_as::<EventRow>()
            .await?
            .map(|row| row.0),
    )
}

pub async fn upcoming(org: i64, today: &str) -> laravel::Result<Vec<Event>> {
    let rows=db::query!("SELECT * FROM events WHERE org={org} AND kind!='雛形' AND status!='中止' AND (day IS NULL OR day>={today}) AND coalesce(internal,external,day)>={today}").select_as::<EventRow>().await?;
    Ok(rows.into_iter().map(|row| row.0).collect())
}
pub async fn delete(org: i64, id: &str) -> laravel::Result<()> {
    db::query!("DELETE FROM events WHERE org={org} AND id={id}")
        .delete()
        .await?;
    Ok(())
}
