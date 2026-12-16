# 蓮華 運用手順

作業場所は apps/renge。旧ルートの Taskfile と .env は旧 PostgreSQL 版専用。新規ディレクトリ・未使用のプロジェクト名で始める。Docker Compose v2 形式。

```sh
umask 077
test ! -e .env && sed "s|^APP_KEY=.*|APP_KEY=base64:$(openssl rand -base64 32)|" .env.example >.env
export COMPOSE_PROJECT_NAME=renge-dojo01
docker compose config -q
docker compose build app
docker compose run --rm app renge migrate --force
docker compose run --rm app renge renge:user 道院長 admin@example.test --org 第一道院
docker compose up -d --no-build --wait
```

パスワードは対話入力（12〜72バイト）。http://127.0.0.1:8304/login で登録したメール・パスワードを入力し団体を選択。新規ユーザーだけ作るときは --org を省く。鍵・DB・バックアップは非公開で保管。開発は npm ci --ignore-scripts && npm run build、cargo run --locked -- migrate、cargo run --locked -- renge:user ...、cargo run --locked。検証は cargo fmt --check、cargo clippy --locked --all-targets、cargo test --locked。テストはメモリ DB。

## 旧 PostgreSQL

書き込みを停止し、読み取り専用接続の psql -XqAt -v ON_ERROR_STOP=1 -f tools/export.sql > /保護領域/export.json で取得。旧 DB は単団体の前提。移行先に管理者を作り、sqlite3 で organizations の id と name を確認。アプリ停止中にバックアップしてから Python 3.11 以上で python3 tools/import_pg.py /path/to/renge.sqlite --org 1 < /保護領域/export.json を実行する。1 は実際の移行先に置換。元の件数と照合。複数回の実行は imports で拒否。失敗時はトランザクションを破棄。移行試験は空の migrate 済みファイルを指定して python3 tools/test_import.py renge.sqlite < tools/fixture.json を実行する。テストはメモリのコピーに書く。

## 更新と復旧

VPS 用は同じ CPU のビルド機で RENGE_IMAGE=renge:版名 を export してビルド。docker save renge:版名 > renge.tar、持込先で docker load < renge.tar。VPS の .env に同じ RENGE_IMAGE、APP_ENV=production、APP_DEBUG=false、APP_URL=https://実ドメイン、SITE=実ドメイン、HTTP_BIND=0.0.0.0:80、HTTPS_BIND=0.0.0.0:443、SESSION_SECURE_COOKIE=true を設定する。アプリは内部ネットワークのみ。証明書は certificates に保存。初回は build を省略して --no-build で起動する。

```sh
umask 077
backup="renge-$(date +%Y%m%d%H%M%S).sqlite"
docker compose exec -T app sqlite3 /data/renge.sqlite ".backup '/tmp/snapshot.db'"
docker compose exec -T app cat /tmp/snapshot.db > "$backup"
sqlite3 "$backup" 'PRAGMA integrity_check; PRAGMA foreign_key_check; SELECT count(*) FROM events;'
```

更新は書き込みを止めて上記を実施後、docker compose stop、イメージ切替、migrate --force、up -d --no-build --wait。切り戻しは旧イメージと対応するスナップショットを使う。次は未使用の別プロジェクトに復元する例。復元後の件数・整合性、ログインを確認してから切替。元のボリュームは維持する。

```sh
export COMPOSE_PROJECT_NAME=renge-restore01
docker compose run --rm -T app sh -ec 'test ! -e /data/renge.sqlite && cat > /data/renge.sqlite' < "$backup"
docker compose run --rm -T app sqlite3 /data/renge.sqlite 'PRAGMA integrity_check; PRAGMA foreign_key_check; SELECT count(*) FROM events;'
HTTP_BIND=127.0.0.1:8305 HTTPS_BIND=127.0.0.1:8445 docker compose up -d --no-build --wait
```
