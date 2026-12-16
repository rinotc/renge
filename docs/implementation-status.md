# 蓮華 実装記録

基点はローカル main の c99b61241faa4aee9d852d0977ce3c0e8c5ae479。専用 worktree は /Users/toshinori.chiba/.codex/worktrees/renge-migration/renge。元の AD は対象外。統合先 codex/renge-integration、各ブランチを検証後に fast-forward する。

## 移行前
- Rust 1.100.0。別 target、既存 .env と DB を使わず cargo test --locked --workspace --offline。単体34件成功、出欠とページングの doctest の import が誤り。cargo fmt --all -- --check は9ファイル差分。修正後は単体34件・文書3件成功。
- Axum の一覧、作成・詳細・削除、参加者登録・削除・出欠、Askama の HTMX 断片、400/404、リクエスト ID と本文を含めないログを移植対象にした。旧版は入力日時を UTC として保存するため、移行時は瞬間を保持して東京日付を計算する。
- 公式 CLI 0.5.5 で一時領域に laravel new --rust probe を生成。Laravel Rust =0.4.0、SQLite ドライバは rusqlite 0.43 / libsqlite3-sys 0.40。旧 SeaORM/SQLx の libsqlite3-sys 0.30 とは Cargo の links が競合するため独立 Cargo workspace にする。新アプリから旧 ORM へ書き込まない。
- 次は SQLite 実証、移行・回帰、団体権限、年間運営。

## 移行
- 旧版を一時コピーで loopback に限定し、PostgreSQL 17 の tmpfs で14 HTTP 操作を確認。架空1行事・3参加者を tools/export.sql で抽出。tools/test_import.py で東京年度境界、ID、日時、関連、出欠、件数、所属先不正・無効出欠の全件ロールバック、再投入拒否を確認。
- Laravel Rust の公式 installation / authentication / authorization / database / deployment / social-login とインストール版 docs を照合。最小アプリ cargo build --release、migrate、認証・HTML・403 成功。apps/renge で同版のセッション・ポリシー・DB・MiniJinja、HTMX 2.0.8 と DaisyUI 5.5.14。値型を再利用。旧 Repository は団体キーがないので新経路は Laravel のパラメータ付きクエリを使用。
- cargo fmt --check、cargo clippy --locked --all-targets、cargo test --locked（認証・行事 CRUD のうち作成/表示/削除、出欠・エラー・断片・ID）成功。docker compose config -q、build app、migrate、管理者 CLI、up --wait、Caddy 経由の /login 成功。Compose CLI 5.3.0。次は所属設定、団体間拒否、年度運営。
- Chrome 1280/390px でログイン・団体選択・ログアウト操作。DaisyUI stack の重なりを解消。

## Phase 1A
- 移行 ccdd828 を統合。CLI で団体と初回管理者、所属管理で既存アカウントを追加・変更。最後の管理者をDBトリガーでも保護。権限表は apps/renge/OPERATIONS.md。
- fmt、clippy、cargo test --locked 3件成功。兼籍・未所属・無効・閲覧者・混在親子・別団体URL・旧フォーム・権限変更と拒否後の件数をHTTP検証。Google は公式 social と事前の subject 登録、未設定時404を確認。実OAuthは鍵なしで保留。次は年度、タスク、期限、複製。
