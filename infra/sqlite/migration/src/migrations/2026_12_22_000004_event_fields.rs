use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE event_templates(
            org INTEGER NOT NULL REFERENCES organizations(id),
            id TEXT NOT NULL, name TEXT NOT NULL,
            PRIMARY KEY(org,id), UNIQUE(org,name)
        )",
        "CREATE TABLE event_fields(
            org INTEGER NOT NULL, event TEXT NOT NULL, position INTEGER NOT NULL CHECK(position>=0),
            key TEXT, label TEXT NOT NULL, kind TEXT NOT NULL CHECK(kind IN ('user','text','multiline_text','date','time','single','multi')),
            PRIMARY KEY(org,event,position), UNIQUE(org,event,position,kind), UNIQUE(org,event,key), UNIQUE(org,event,label),
            FOREIGN KEY(org,event) REFERENCES events(org,id) ON DELETE CASCADE
        )",
        "CREATE TABLE event_field_options(
            org INTEGER NOT NULL, event TEXT NOT NULL, field INTEGER NOT NULL,
            position INTEGER NOT NULL CHECK(position>=0), label TEXT NOT NULL,
            PRIMARY KEY(org,event,field,position), UNIQUE(org,event,field,label),
            FOREIGN KEY(org,event,field) REFERENCES event_fields(org,event,position) ON DELETE CASCADE
        )",
        "CREATE TABLE event_field_user_values(
            org INTEGER NOT NULL, event TEXT NOT NULL, field INTEGER NOT NULL,
            kind TEXT GENERATED ALWAYS AS ('user') VIRTUAL,
            uid INTEGER NOT NULL,
            PRIMARY KEY(org,event,field),
            FOREIGN KEY(org,event,field,kind) REFERENCES event_fields(org,event,position,kind) ON DELETE CASCADE,
            FOREIGN KEY(org,uid) REFERENCES memberships(org,uid)
        )",
        "CREATE TABLE event_field_text_values(
            org INTEGER NOT NULL, event TEXT NOT NULL, field INTEGER NOT NULL,
            kind TEXT GENERATED ALWAYS AS ('text') VIRTUAL,
            value TEXT NOT NULL CHECK(length(value) BETWEEN 1 AND 255 AND instr(value,char(10))=0 AND instr(value,char(13))=0),
            PRIMARY KEY(org,event,field),
            FOREIGN KEY(org,event,field,kind) REFERENCES event_fields(org,event,position,kind) ON DELETE CASCADE
        )",
        "CREATE TABLE event_field_multiline_text_values(
            org INTEGER NOT NULL, event TEXT NOT NULL, field INTEGER NOT NULL,
            kind TEXT GENERATED ALWAYS AS ('multiline_text') VIRTUAL,
            value TEXT NOT NULL CHECK(length(value) BETWEEN 1 AND 10000),
            PRIMARY KEY(org,event,field),
            FOREIGN KEY(org,event,field,kind) REFERENCES event_fields(org,event,position,kind) ON DELETE CASCADE
        )",
        "CREATE TABLE event_field_date_values(
            org INTEGER NOT NULL, event TEXT NOT NULL, field INTEGER NOT NULL,
            kind TEXT GENERATED ALWAYS AS ('date') VIRTUAL,
            value TEXT NOT NULL CHECK(length(value)=10 AND date(value,'+0 days') IS value),
            PRIMARY KEY(org,event,field),
            FOREIGN KEY(org,event,field,kind) REFERENCES event_fields(org,event,position,kind) ON DELETE CASCADE
        )",
        "CREATE TABLE event_field_time_values(
            org INTEGER NOT NULL, event TEXT NOT NULL, field INTEGER NOT NULL,
            kind TEXT GENERATED ALWAYS AS ('time') VIRTUAL,
            value TEXT NOT NULL CHECK(length(value)=5 AND strftime('%H:%M',value) IS value AND substr(value,1,2) BETWEEN '00' AND '23'),
            PRIMARY KEY(org,event,field),
            FOREIGN KEY(org,event,field,kind) REFERENCES event_fields(org,event,position,kind) ON DELETE CASCADE
        )",
        "CREATE TABLE event_field_single_values(
            org INTEGER NOT NULL, event TEXT NOT NULL, field INTEGER NOT NULL,
            kind TEXT GENERATED ALWAYS AS ('single') VIRTUAL,
            option_position INTEGER NOT NULL,
            PRIMARY KEY(org,event,field),
            FOREIGN KEY(org,event,field,kind) REFERENCES event_fields(org,event,position,kind) ON DELETE CASCADE,
            FOREIGN KEY(org,event,field,option_position) REFERENCES event_field_options(org,event,field,position) ON DELETE CASCADE
        )",
        "CREATE TABLE event_field_multi_values(
            org INTEGER NOT NULL, event TEXT NOT NULL, field INTEGER NOT NULL,
            kind TEXT GENERATED ALWAYS AS ('multi') VIRTUAL,
            position INTEGER NOT NULL CHECK(position>=0), option_position INTEGER NOT NULL,
            PRIMARY KEY(org,event,field,position),
            FOREIGN KEY(org,event,field,kind) REFERENCES event_fields(org,event,position,kind) ON DELETE CASCADE,
            FOREIGN KEY(org,event,field,option_position) REFERENCES event_field_options(org,event,field,position) ON DELETE CASCADE,
            UNIQUE(org,event,field,option_position)
        )",
        "CREATE TABLE event_template_fields(
            org INTEGER NOT NULL, template TEXT NOT NULL, position INTEGER NOT NULL CHECK(position>=0),
            key TEXT, label TEXT NOT NULL, kind TEXT NOT NULL CHECK(kind IN ('user','text','multiline_text','date','time','single','multi')),
            PRIMARY KEY(org,template,position), UNIQUE(org,template,key), UNIQUE(org,template,label),
            FOREIGN KEY(org,template) REFERENCES event_templates(org,id) ON DELETE CASCADE
        )",
        "CREATE TABLE event_template_field_options(
            org INTEGER NOT NULL, template TEXT NOT NULL, field INTEGER NOT NULL,
            position INTEGER NOT NULL CHECK(position>=0), label TEXT NOT NULL,
            PRIMARY KEY(org,template,field,position), UNIQUE(org,template,field,label),
            FOREIGN KEY(org,template,field) REFERENCES event_template_fields(org,template,position) ON DELETE CASCADE
        )",
        "CREATE VIEW event_field_values AS
            SELECT org,event,field,0 position,CAST(uid AS TEXT) value FROM event_field_user_values
            UNION ALL SELECT org,event,field,0,value FROM event_field_text_values
            UNION ALL SELECT org,event,field,0,value FROM event_field_multiline_text_values
            UNION ALL SELECT org,event,field,0,value FROM event_field_date_values
            UNION ALL SELECT org,event,field,0,value FROM event_field_time_values
            UNION ALL SELECT v.org,v.event,v.field,0,o.label
              FROM event_field_single_values v JOIN event_field_options o
                ON (v.org,v.event,v.field,v.option_position)=(o.org,o.event,o.field,o.position)
            UNION ALL SELECT v.org,v.event,v.field,v.position,o.label
              FROM event_field_multi_values v JOIN event_field_options o
                ON (v.org,v.event,v.field,v.option_position)=(o.org,o.event,o.field,o.position)",
        "CREATE VIEW event_details AS
            WITH linked AS (
                SELECT f.org,f.event,
                MAX(CASE WHEN f.key='owner' THEN CAST(v.value AS INTEGER) END) owner,
                MAX(CASE WHEN f.key='day' THEN v.value END) day,
                MAX(CASE WHEN f.key='month' THEN CAST(v.value AS INTEGER) END) month,
                MAX(CASE WHEN f.key='status' THEN v.value END) status,
                MAX(CASE WHEN f.key='time' THEN v.value END) time,
                MAX(CASE WHEN f.key='end_day' THEN v.value END) end_day,
                MAX(CASE WHEN f.key='location' THEN v.value END) location,
                MAX(CASE WHEN f.key='description' THEN v.value END) description,
                MAX(CASE WHEN f.key='external' THEN v.value END) external,
                MAX(CASE WHEN f.key='internal' THEN v.value END) internal,
                MAX(CASE WHEN f.key='payment' THEN v.value END) payment,
                MAX(CASE WHEN f.key='publication' THEN v.value END) publication,
                MAX(CASE WHEN f.key='note' THEN v.value END) note
                FROM event_fields f JOIN event_field_values v
                ON (f.org,f.event,f.position)=(v.org,v.event,v.field)
                WHERE f.key IS NOT NULL GROUP BY f.org,f.event
            )
            SELECT e.*, l.owner,l.day,l.month,l.end_day,l.location,l.description,
                l.external,l.internal,l.payment,l.publication,l.note,
                l.day || 'T' || l.time || ':00+09:00' starts_at,
                coalesce(l.status,CASE WHEN l.day IS NOT NULL THEN '確定'
                    WHEN l.month IS NOT NULL THEN '月のみ' ELSE '未定' END) status
            FROM events e LEFT JOIN linked l ON (e.org,e.id)=(l.org,l.event)",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
