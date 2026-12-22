# 蓮華 運用手順

作業場所は apps/renge。開発タスクはルートの Taskfile.yml を参照。ルートの .env は旧 PostgreSQL 用。新規ディレクトリ・未使用のプロジェクト名で始める。Docker Compose v2 形式。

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

パスワードは対話入力（12〜72バイト）。http://127.0.0.1:8304/login で登録したメール・パスワードを入力し団体を選択。新規ユーザーだけ作るときは --org を省く。鍵・DB・バックアップは非公開で保管。開発は npm ci --ignore-scripts && npm run build、cargo run --locked -- migrate、cargo run --locked -- renge:user ...、cargo run --locked。全体の検証はリポジトリのルートで task ci を実行。テストはメモリ DB。

## Google ログインと管理者の初期設定

上記のパスワードによる起動例は Google 未設定のローカル開発用です。通常運用は新しい DB を使い、初期ユーザーの CLI 作成を省きます。

1. APP_ENV=production、APP_DEBUG=false、HTTPS の APP_URL、GOOGLE_CLIENT_ID、GOOGLE_CLIENT_SECRET を設定します。Google 側のリダイレクト先は APP_URL に /auth/google/callback を付けた URL です。外向き通信を許可するため、Compose の起動時は `docker compose -f compose.yaml -f compose.google.yaml up -d --wait` を使います。
2. 運営者本人が Google でログインすると、確認済みのメールと Google の sub を持つ利用者が作成されます。初期状態は所属なしです。別の sub と同じメールの登録は拒否します。
3. 本人の登録を確認し、サーバーで `docker compose exec app renge renge:system-admin 本人のメール` を実行します。次のアクセスで認証アプリに設定キーを登録し、6桁のコードを入力します。団体管理者も同じ手順で登録します。設定キーは APP_KEY で暗号化するため鍵を保管してください。
4. 認証端末の紛失時は、サーバー運営者が別の方法で本人確認後、`docker compose exec app renge renge:reset-factor 本人のメール` を実行します。既存セッションが失効し、再ログイン後に管理者が再登録できます。
5. 利用者の停止・再開はシステム管理の利用者詳細で行います。停止前のセッションは再開後も失効します。最後の有効な団体管理者の停止には後任が必要です。
6. Google 障害時は認証アプリを登録済みのシステム管理者に限り、サーバーで `docker compose exec app renge renge:recovery 本人のメール` を実行します。ログイン画面の「システム管理者の緊急ログイン」に10分間有効な使い切りコードを入力し、認証アプリで追加確認します。

## システム管理から団体を追加する

初期管理者に先に Google でログインしてもらい、団体選択の「システム管理」→「団体管理」→「団体を登録」（/system/organizations/new）から団体名と本人のメールを指定します。Google 未設定のローカル開発時は氏名とパスワードを指定して作成することもできます。

システム権限だけでは団体の業務画面に入れない。作成した団体は一覧に表示され、作成者・初期管理者・作成日時は tenant_creations に記録される。

## 旧 PostgreSQL

書き込みを停止し、読み取り専用接続の psql -XqAt -v ON_ERROR_STOP=1 -f tools/export.sql > /保護領域/export.json で取得。旧 DB は単団体の前提。移行先に管理者を作り、sqlite3 で organizations の id と name を確認。アプリ停止中にバックアップしてから Python 3.11 以上で python3 tools/import_pg.py /path/to/renge.sqlite --org 1 < /保護領域/export.json を実行する。1 は実際の移行先に置換。元の件数と照合。取込元の識別子は legacy-postgres 固定で、成功は SQLite ファイル全体で1回限り。別団体を指定しても再実行は imports で拒否。失敗時はトランザクションを破棄。移行試験は空の migrate 済みファイルを指定して python3 tools/test_import.py renge.sqlite < tools/fixture.json を実行する。テストはメモリのコピーに書く。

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

## 困ったときの切り分け

作業前に対象の Compose プロジェクト名と作業ディレクトリを確認する。別プロジェクトで起動すると空のデータ領域が作られるため、行事が消えたように見えても再取込やボリューム削除をしない。

|症状|最初に確認すること|次の操作|
|---|---|---|
|接続できない|docker compose ps で app の health と caddy のポートを確認|ローカル既定では同じ端末から curl -fsS http://127.0.0.1:8304/up を実行。失敗なら docker compose logs --tail=80 app caddy で起動エラーを調べる|
|ログイン後に団体が出ない|そのアカウントの有効な所属|対象団体の管理者が所属管理で確認。Googleの紐付けだけでは所属は増えない|
|切替後に更新を拒否された|団体名、担当権限、開いたままの別タブ|対象団体を選び直し、詳細からフォームを開き直す|
|複製時の競合|既に適用されていないか、確認中に担当や行事が変わっていないか|複製先年度を確認してから必要な分だけ再選択|
|復元後に件数が違う|スナップショット取得時の団体別件数、復元先プロジェクト|切替を見送り、元の DB とバックアップを保全。別の空ボリュームで再確認|

障害の照合には発生時刻とリクエスト ID を使う。ログ全文、環境ファイル、DB、受取コード、名簿は公開 Issue に貼らない。復元の合格条件は integrity_check が ok、foreign_key_check が空、主要件数が一致し、所属切替・名簿・担当状況が復元時点と合うこと。DB に加えて対応する鍵とイメージの版も非公開で管理する。

## 権限

|対象|管理者|運営担当|閲覧者|
|---|---|---|---|
|所属、年度役割、年度更新|可|不可|不可|
|行事の参照・検索|可|可|可|
|行事の作成|可|可|不可|
|編集・削除・参加者の個人情報・分担|全行事|責任者の行事|不可|
|タスク進捗|全件|責任者又は主副担当|不可|

所属管理で招待先のメールを入力し、発行したリンクをコピーして本人に渡す。本人は同じブラウザでリンクを開き、宛先と同じアカウントでログインし、団体名を確認して承諾する。招待は72時間・1回限りで、取り消し・再発行が可能。参加後は閲覧者となり、管理者が所属管理で権限を変更できる。複数団体へは各団体で登録する。ログインだけでは権限は付かない。団体切替時に CSRF トークンを更新し、書き込みでは対象団体をセッションと照合する。最後の管理者の降格は 409。異なる団体のレコードは 404。無効化後は再ログイン不要でアクセスが止まる。

## 年間行事

開発専用サンプルは APP_ENV=local で docker compose exec app renge renge:sample admin@example.test を一回実行し、団体切替で「開発用・架空道院」を選ぶ。架空担当のパスワードは毎回ランダムで破棄。運用環境では実行しない。

年度役割で主副を決めてからタスクの担当役割を指定する。個別指定は行事で優先チェックを入れる。引き継ぎチェックは同年度・同役割の未完了分（個別指定を含む）を変更する。資料は HTTPS リンク。閲覧者にも公開してよい手順・リンクだけを記載する。

複製は管理者が年度更新で対象を選択する。12か月後が翌年度、1か月後が次月、0は同時期の別回。月末日は対象月の末日までに丸める。単発・中止・雛形は明示選択する。複製先の開催日は仮、時刻は再設定。担当は複製先の年度役割から解決。日程変更でも複製でも適用前に確認する。確認中に元データが変わった場合は409となり再確認が必要。

## 申込・リマインド

有効な所属者は詳細画面の「参加申込」から自分だけ回答できる。名簿は管理者と運営担当の行事責任者のみ。締切には内部締切、外部締切、開催日の順で最初に設定済みの日付を使い、日本時間の当日終了まで（開催日を上限）とする。名簿の手入力で登録済み所属者とメールが一致した場合は本人の回答に紐付ける。旧データは自動でユーザーに紐付けない。
未回答の抽出対象は当該行事の名簿の未定者。テスト記録は団体・行事・参加者・東京日付の組で一意。実通知は行わない。LINE のアダプタは Laravel の HTTP fake のみで試験し、アプリの送信経路には接続しない。

## 団体間共有

初期状態は共有なし。受取団体の管理者が「共有」で1回限り有効なコードを発行し、共有元の管理者に手渡す。送信側は詳細で定型の公開名を選び、コードを入力。受取団体の管理者が「共有」で承認する。コードは24時間で失効し、使用前でも無効化可能。

雛形は申請時点の定型タスク名・相対日数・基準だけを渡す。定型外のタスク名は「準備」となり、固定日は共有しない。受取側は年度を選び一度だけ匿名化済み雛形を取り込める。通常の行事は合同開催として日程が連動し、相手の管理者が人数のみを回答する。双方の管理者は解除可能。以降の参照は止まるが、すでに取り込まれた受取団体の独立した雛形は残る。

## 行事候補

「資料から行事候補を抽出」に 2027年4月2日 総会 のように年を含む日付と行事名を1行に1件貼る。小規模な例文から学習した文字2連の分類器が締切らしい行を除く。曖昧な行、複数日、曜日、個人情報は目視で確認。候補を選ぶと作成欄に仮予定として入り、登録を押すまで保存されない。抽出時の外部通信なし。node --test tests/candidates.mjs で検証できる。

任意の定期処理には docker compose exec -T app renge renge:remind 団体番号 管理者番号 を使用できる。スケジューラ自体は未設定。対象は締切または開催日が判明し、受付期間内の行事。毎回対象管理者の有効な所属を確認し、手動実行と同じ一意制約でテスト記録を冪等にする。外部には送信しない。

Compose では Caddy のみを入口にして転送ヘッダーを信頼し、アクセスログは JSON にする。アプリのポートを直接公開しない。単体起動で RENGE_CADDY は設定しない。

## 団体の保守と引き継ぎ

/system のダッシュボードには全体の件数と直近5件の操作が表示されます。各一覧は20件ずつ表示され、検索条件・ページ番号をURLに保持します。

「団体管理」（/system/organizations）では団体名、利用状態、管理者2人未満で絞り込めます。「利用者管理」（/system/users）では氏名・メールアドレス、利用状態、システム管理者で絞り込めます。所属人数は有効な所属、行事件数は全年度の雛形を含む件数です。管理者が2人未満の団体は強調表示します。

- 団体名から改名・利用停止・再開ができます。停止は次の所属確認から有効で、団体選択と定期リマインドも対象です。他団体の所属や、すでに許可した団体間共有は維持されます。
- 後任の本人確認後、既存アカウントのメールを指定して管理者に追加し、前任を閲覧者に変更します。無効な所属は追加時に有効になります。前任の閲覧も止める場合は後任が所属管理で無効にします。
- 利用者名から所属を確認し、他者のシステム権限を付与・解除できます。自分への団体管理者付与や自分のシステム権限変更はできません。
- システム管理での変更と CLI のシステム権限付与を記録します。「操作履歴」（/system/audit-logs）では日時（日本時間）・実行者・操作・対象を検索できます。団体詳細と利用者詳細から対象別の履歴を開けます。利用者別の履歴はその利用者を対象とした操作を表示します。本人が実行した操作は実行者で検索してください。

## 全団体へのお知らせ

「お知らせ管理」（/system/notices）→「新規作成」で見出しと本文を入力し、掲載を確認します。ログイン済みの全利用者が団体選択画面と行事一覧で確認できます。所属のない利用者にも表示されるため、個人情報や団体固有の情報は掲載しないでください。外部送信はありません。

訂正時は掲載を取り下げ、正しい内容を新たに掲載してください。取り下げは次回の画面読み込みで反映されます。本文はデータベースに残り、操作履歴には掲載時の見出しと対象番号が残ります。
