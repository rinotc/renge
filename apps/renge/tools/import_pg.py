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
            db.execute("""INSERT INTO events(org,id,title,description,location,starts_at,created_at,year,day,status)
                       VALUES(?,?,?,?,?,?,?,?,?,'確定')""",
                       (org, key, row['title'], row['description'], row['location'], row['starts_at'],
                        row['created_at'], start.year - (start.month < 4), start.date().isoformat()))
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
