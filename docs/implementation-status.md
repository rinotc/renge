# 蓮華 実装記録

基点はローカル main の c99b61241faa4aee9d852d0977ce3c0e8c5ae479。専用 worktree は /Users/toshinori.chiba/.codex/worktrees/renge-migration/renge。元の AD は対象外。統合先 codex/renge-integration、各ブランチを検証後に fast-forward する。

## 移行前
- Rust 1.100.0。別 target、既存 .env と DB を使わず cargo test --locked --workspace --offline。単体34件成功、出欠とページングの doctest の import が誤り。cargo fmt --all -- --check は9ファイル差分。修正後は単体34件・文書3件成功。
- Axum の一覧、作成・詳細・削除、参加者登録・削除・出欠、Askama の HTMX 断片、400/404、リクエスト ID と本文を含めないログを移植対象にした。旧版は入力日時を UTC として保存するため、移行時は瞬間を保持して東京日付を計算する。
- 公式 CLI 0.5.5 で一時領域に laravel new --rust probe を生成。Laravel Rust =0.4.0、SQLite ドライバは rusqlite 0.43 / libsqlite3-sys 0.40。旧 SeaORM/SQLx の libsqlite3-sys 0.30 とは Cargo の links が競合するため独立 Cargo workspace にする。新アプリから旧 ORM へ書き込まない。
- 次は SQLite 実証、移行・回帰、団体権限、年間運営。
