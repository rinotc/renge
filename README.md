# 蓮華（れんげ）

道院・支部の年間行事、準備の分担、参加申込、翌年度への引き継ぎを管理します。新アプリは [apps/renge](apps/renge) の Laravel Rust 0.4.0 版です。各団体の記録は同じ SQLite に保存し、有効な所属と担当範囲でアクセスを制限します。

## 目的別の入口

- 初めて使う方は [画面付き利用ガイド](https://github.com/rinotc/renge/wiki) から、担当の確認や出欠回答に進めます。
- 運営を引き継ぐ方は [年度更新の手順](https://github.com/rinotc/renge/wiki/年度更新) と [試行チェックリスト](https://github.com/rinotc/renge/wiki/試行) をご覧ください。
- 設置・開発する方は [技術資料と検証範囲](docs/README.md) から構成図・ER図・障害対応を確認できます。
- 複数団体を管理する方は [システム管理の初期設定](apps/renge/OPERATIONS.md#システム管理から団体を追加する) を行うと、団体選択画面から団体の作成と初期管理者の設定ができます。

## 初回起動

通常運用では Google ログインを使用します。[Google の設定と管理者の登録](apps/renge/OPERATIONS.md#google-ログインと管理者の初期設定)を参照してください。

### ローカル開発用の起動

Docker Compose v2 と Task を用意し、新しいプロジェクト名で起動します。旧版の DB と環境ファイルは使いません。

```sh
export COMPOSE_PROJECT_NAME=renge-dojo01
task dev
docker compose -f apps/renge/compose.yaml exec app renge renge:user 道院長 admin@example.test --org 第一道院
```

パスワードを対話入力し、[ログイン](http://127.0.0.1:8304/login) で同じメールとパスワードを使い、団体を選びます。次回からは同じプロジェクト名で task dev を実行してください。停止は task stop。初期管理者の再作成は不要です。

- 年度役割を設定し、行事詳細でタスクを追加します。期限は日程の変更時に再計算候補を確認できます。
- 次の年度には「年度更新・繰り返し開催」から対象を選びます。申し送り、未割当、相対期限を確認してから適用します。
- 団体間の共有は任意です。リマインドはテスト記録専用です。

[運用・権限・移行・復元手順](apps/renge/OPERATIONS.md) と [検証状況](docs/implementation-status.md) を参照してください。

## 開発

リポジトリのルートを IDE で開きます。ルートの Cargo ワークスペースに、デプロイ単位の [apps/renge](apps/renge) と、ドメイン、アダプタ、共有ライブラリが含まれます。ユースケースは各アプリの `src/usecases` に置きます。[各レイヤの役割](docs/architecture.md#実装をたどる) を参照してください。

```sh
task ci
cargo test -p renge --locked
```

旧データの移行用に PostgreSQL のスキーマと ORM を [infra/postgres](infra/postgres) に分離しています。
