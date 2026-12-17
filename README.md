# 蓮華（れんげ）

道院・支部の年間行事、準備の分担、参加申込、翌年度への引き継ぎを管理します。新アプリは [apps/renge](apps/renge) の Laravel Rust 0.4.0 版です。各団体の記録は同じ SQLite に保存し、有効な所属と担当範囲でアクセスを制限します。

## 目的別の入口

- 初めて使う方は [画面付き利用ガイド](https://github.com/rinotc/renge/wiki) から、担当の確認や出欠回答に進めます。
- 運営を引き継ぐ方は [年度更新の手順](https://github.com/rinotc/renge/wiki/年度更新) と [試行チェックリスト](https://github.com/rinotc/renge/wiki/試行) をご覧ください。
- 設置・開発する方は [技術資料と検証範囲](docs/README.md) から構成図・ER図・障害対応を確認できます。

## 初回起動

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

独立した Cargo workspace のため、アプリの検査は apps/renge で実行します。ルートの task ci では旧版のテストも実行します。

```sh
cd apps/renge
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
node --test tests/candidates.mjs
```

## 旧版

Axum・PostgreSQL 版のソースは回帰比較用に保持しています。[旧手順](docs/legacy.md) の task コマンドは task -t Taskfile.legacy.yml に読み替えてください。ルートの docker-compose.yml と .env.example は旧版専用です。
