# 構成と設計判断

[技術資料](README.md) / [データ辞書](data-model.md) / [検証範囲](coverage.md)

## 1台のサーバーで動く構成

```mermaid
flowchart LR
  U["PC・スマホ"] --> C["Caddy"]
  C -->|backend| A["Laravel Rust 0.4.0"]
  C --> K["証明書と設定"]
  A --> D[("SQLite /data/renge.sqlite")]
  A --> V["MiniJinja + HTMX + DaisyUI"]
  V -->|HTML| U
  P["旧 PostgreSQL"] -->|一回限りの JSON| I["import_pg.py"]
  I --> D
```

[Compose](../apps/renge/compose.yaml) の公開入口は Caddy。ローカルの標準 HTTP は 127.0.0.1:8304。app は内部ネットワークの 8000 で待ち受け、ヘルスチェックに /up を使う。RENGE_CADDY=1 では転送ヘッダーを信頼するため app を直接公開しない。Google 利用時のみ外向き接続用の追加構成を使う。

年間数十件を少人数で扱う前提で、SQLite ファイルをローカルボリュームに置く。接続設定は外部キー有効、WAL、busy_timeout 5000ms。複数の書き込みは競合し得るため、人の判断を待つ処理はトランザクションから外す。冗長化や複数ホストの同時書き込みは想定していない。

## 実装をたどる

ルートの [Cargo.toml](../Cargo.toml) で依存関係を管理する。アプリのビルドには Rust 1.99 以上を使う。

|配置先|担当|
|---|---|
|[apps/renge](../apps/renge)|デプロイ単位。起動、認証・ルーティングの設定、マイグレーションの登録、テンプレート、結合テスト|
|[apps/renge/src/handlers](../apps/renge/src/handlers)|HTTP ルーティング、リクエスト処理、セッション、トランザクション|
|[apps/renge/src/commands](../apps/renge/src/commands)|管理者作成、Google アカウント連携、リマインド、サンプル作成の CLI|
|[apps/renge/src/presenters](../apps/renge/src/presenters)|行事詳細の表示時刻とチェックリストの整形|
|[apps/renge/src/usecases](../apps/renge/src/usecases)|年度更新・日程変更のプレビューと確定、本人申込、リマインド|
|[adapters/line](../adapters/line/src)|LINE 送信クライアント。現在はテストのみで使用|
|[domains/event](../domains/event/src)|行事と参加者の値オブジェクト、年度・締切、行事とタスクの複製、申込期間|
|[adapters/sqlite](../adapters/sqlite/src)|行事・タスク・認証・名簿・共有・引き継ぎの SQL、ScheduleRepository と RegistrationRepository の実装|
|[infra/sqlite/migration](../infra/sqlite/migration)|SQLite のマイグレーション定義。追加するファイルは src/migrations に置く。|
|[libs](../libs)|Clock、メールアドレス、モデリングなどの共通機能|

各アプリは自身のユースケースを持つ。複数のアプリで共有する行事のルールや[リポジトリのトレイト](../domains/event/src/repositories.rs)は domains/event に置く。SQLite アダプタがこのトレイトを実装し、アプリが実装を選ぶ。

年度更新では Laravel が認証済みの所属とセッションを読み、SQLite アダプタをユースケースに渡す。確定時は一つのトランザクションで nonce を取得し、元の行事・タスク・役割とプレビューを照合してから保存する。途中で競合した場合は nonce を含めてロールバックする。

旧 PostgreSQL のスキーマと ORM は SQLite のネイティブ依存が異なるため、[別ワークスペース](../infra/postgres/Cargo.toml) で管理する。

## 認証から更新まで

1. Laravel のセッションで利用者を特定する。メールログインには毎分5回の制限を設定。Google は既存ユーザーに事前登録した subject で照合する。
2. 団体選択時に有効な所属を確認し、セッションの org を更新する。古いプレビューを破棄し CSRF トークンを更新する。
3. 業務リクエストでは Scope が所属を再取得する。書き込みではフォームの org も照合する。管理者、行事責任者、タスク担当の操作範囲は [権限表](../apps/renge/OPERATIONS.md) を参照。
4. 一覧・詳細・更新で org を条件に含め、子は親の ID も照合する。HTMX の名簿更新も同じ認可を通す。参加者一覧と本人の回答照会は分ける。
5. 例外は明示的な共有。管理者の申請と相手の承認を経て、定型名と相対期限、または日程と人数を渡す。一般の行事詳細へのアクセス権は増やさない。

## プレビューと確定の境界

```mermaid
sequenceDiagram
  actor U as 管理者
  participant A as アプリ
  participant S as セッション
  participant D as SQLite
  U->>A: 行事を選択して複製を確認
  A->>D: 元の行事・タスク・複製先年度の役割を取得
  A->>S: 変更前後の値、所属、利用者、nonce を保存
  A-->>U: 新旧期限・未割当・申し送り
  U->>A: 確認して適用
  A->>S: プレビューを照合
  A->>D: トランザクション内で権限・重複・元データを再確認
  alt 一致
    A->>D: 全行事と準備タスクを登録して確定
    A-->>U: 複製先年度
  else 競合・権限変更・途中失敗
    A->>D: 一括ロールバック
    A-->>U: 適用を拒否
  end
```

セッション内のプレビューは1件。複数タブで別のプレビューを作ると先の確認は無効になる。日程変更でも元データと権限を再確認し、未完了かつ相対期限のタスクだけを更新する。新たな確認から同じ行事を再度複製することは許容する。
