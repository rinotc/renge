"""Run with an empty migrated database (read only) and synthetic export."""
from copy import deepcopy
import sqlite3
import sys
from pathlib import Path
from import_pg import migrate, json

source = sqlite3.connect(Path(sys.argv[1]).resolve().as_uri()+'?mode=ro',uri=True)
db = sqlite3.connect(':memory:')
source.backup(db)
db.executescript("""
INSERT INTO users(name,email,password) VALUES('架空','dev@example.test','disabled');
INSERT INTO organizations VALUES(1,'架空道院');
INSERT INTO memberships VALUES(1,1,'admin',1);
""")
data = json.load(sys.stdin)
bad = deepcopy(data)
bad['participants'][-1]['attendance']='invalid'
for org, rows in [(2,data),(1,bad)]:
    try:
        migrate(db,org,rows)
    except (sqlite3.IntegrityError,ValueError):
        pass
    else:
        raise AssertionError()
    for table in ('events','participants','imports'):
        assert not db.execute('SELECT * FROM '+table).fetchone()
assert migrate(db,1,data)==(1,3)
event=data['events'][0]
assert db.execute('SELECT id,starts_at,created_at,year,day FROM event_details').fetchone()==(
    event['id'],'2026-04-01T00:00:00+09:00',event['created_at'],2026,'2026-04-01')
assert set(db.execute('SELECT id,event,created_at,attendance FROM participants'))=={
    (p['id'],p['event_id'],p['created_at'],p['attendance']) for p in data['participants']}
try:
    migrate(db,1,data)
except sqlite3.IntegrityError:
    assert db.execute('SELECT count(*) FROM participants').fetchone()==(3,)
else:
    raise AssertionError()
print('団体・日時・出欠・関連・件数・ロールバック・再実行 OK')
