"""Import the one legacy installation from psql -XqAt -f export.sql."""
import argparse
from datetime import datetime, timezone, timedelta
import json
from pathlib import Path
import sqlite3
import sys
from uuid import UUID

def instant(value):
    time = datetime.fromisoformat(value.replace('Z', '+00:00'))
    if time.utcoffset() is None:
        raise ValueError('Timezone missing')
    return time.astimezone(timezone(timedelta(hours=9)))

def migrate(db, org, data):
    db.execute('PRAGMA foreign_keys=ON')
    with db:
        db.execute('BEGIN IMMEDIATE')
        if not db.execute("SELECT 1 FROM memberships WHERE org=? AND active AND role='admin'", (org,)).fetchone():
            raise ValueError('An active administrator is required')
        db.execute("INSERT INTO imports(source,org) VALUES('legacy-postgres',?)", (org,))
        events = set()
        for row in data['events']:
            key = str(UUID(row['id']))
            events.add(key)
            start = instant(row['starts_at'])
            instant(row['created_at'])
            db.execute("""INSERT INTO events(org,id,title,created_at,year)
                       VALUES(?,?,?,?,?)""",
                       (org, key, row['title'], row['created_at'], start.year - (start.month < 4)))
            fields = [
                ('day', '開催日', 'date', start.date().isoformat()),
                ('time', '開始時刻（日本時間）', 'time', start.strftime('%H:%M')),
                ('location', '会場', 'text', row['location']),
                ('description', '内容', 'multiline_text', row['description']),
                ('status', '日程ステータス', 'single', '確定'),
            ]
            for position, (field_key, label, kind, value) in enumerate(fields):
                if not value:
                    continue
                db.execute("""INSERT INTO event_fields(org,event,position,key,label,kind)
                           VALUES(?,?,?,?,?,?)""", (org,key,position,field_key,label,kind))
                if kind == 'single':
                    db.executemany("""INSERT INTO event_field_options(org,event,field,position,label)
                                   VALUES(?,?,?,?,?)""",
                                   [(org,key,position,i,opt) for i,opt in enumerate(('確定','仮','月のみ','未定','中止'))])
                    db.execute("""INSERT INTO event_field_single_values(org,event,field,option_position)
                               VALUES(?,?,?,0)""", (org,key,position))
                else:
                    db.execute(f"""INSERT INTO event_field_{kind}_values(org,event,field,value)
                               VALUES(?,?,?,?)""", (org,key,position,value))
        for row in data['participants']:
            parent = str(UUID(row['event_id']))
            if parent not in events:
                raise ValueError('Unknown event in export')
            instant(row['created_at'])
            db.execute("""INSERT INTO participants(org,event,id,name,email,attendance,created_at)
                       VALUES(?,?,?,?,?,?,?)""", (org,parent,str(UUID(row['id'])),row['name'],
                       row['email'],row['attendance'],row['created_at']))
        if db.execute('PRAGMA foreign_key_check').fetchone():
            raise ValueError('Foreign key check failed')
    return len(events), len(data['participants'])

if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('database',type=Path)
    parser.add_argument('--org',type=int,required=True)
    args = parser.parse_args()
    with sqlite3.connect(args.database.resolve().as_uri()+'?mode=rw', uri=True) as db:
        print('行事・参加者',migrate(db,args.org,json.load(sys.stdin)))
