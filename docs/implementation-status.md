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

## Phase 1B
- 1A da0bb0b 統合。年度・日程・年度役割・分担・進捗・期限・引き継ぎ・雛形・複製・ホーム・開発専用6件を実装。プレビューはサーバー側に置き、再照合、実行キーと一括トランザクションで保護する。
- fmt / clippy / cargo test --locked 6件。東京年度境界、月末、未確定・固定・完了保護、担当の更新、2件目競合時の全件ロールバック、二重送信、参加者除外。Compose 再ビルド、更新、Chrome 1280/390px でログイン・団体切替・行事作成・担当設定・日程再計算・次年度複製・ログアウト成功。次は申し送り・履歴・改善。
- 再起動前後とも行事10件・タスク10件、WAL、integrity_check=ok、外部キー違反なし。

## Phase 2
- 1B da81ba4 統合。手順を改行単位でチェック、HTTPS資料、前回へのリンク、履歴と主副、申し送り、振り返りの採否を実装。管理者が採用すると指定雛形に30日前の確認タスクを1回追加する。
- HTTP で新人が前年リンク・手順・Driveリンクを確認しチェックと完了を保存。管理者以外の採用、二度目の採用を拒否。次は団体内の参加申込と入金・リマインド。
- fmt、clippy、cargo test --locked 計7件成功。

## Phase 3
- 2 1412a1b 統合。所属者の本人申込、締切、名簿・入金、未回答抽出、テスト宛先への重複防止、LINE push アダプタを実装。実送信・鍵は不使用。公開フォームは設けない。
- fmt、clippy、cargo test --locked 8件成功。期限切れ、二重申込、入金権限、名簿の非表示、テスト記録の一意性と LINE HTTP fake を検証。次は団体間の共有。

## Phase 4
- 3 5c1b710 統合。受取コードは管理者発行、24時間・1回のみ。受取側承認後に定型名と相対日数を共有。合同は日程と手動の人数回答のみ。解除時は共有参照を削除し、明示して取り込み済みの匿名雛形は維持する。
- cargo fmt --check、clippy、cargo test --locked 9件成功。第三団体、承認前後、個人・資料除外、取込・人数・解除後の拒否を検証。次はローカル資料候補と全体検証。
- 共有 d86d437。候補は端末内の小規模な統計分類と日付解析。原文送信なし。node --test tests/candidates.mjs 成功。
- 新 README と Taskfile e5b20e4。task setup の新規生成と既存時スキップ、task ci 成功。新規 Compose で全9マイグレーション、Chrome PC・スマホ操作を再確認。追加で CSRF なし403、資料抽出中の通信0、本人申込・入金・テスト記録・チェックリスト・合同の申請、承認、人数回答、解除を390pxで確認。

## 最終確認・再開地点
- 2026-12-17 に専用 worktree で task ci 成功。旧 Rust 37件（単体34・文書3）、新 Rust 9件、Node 1件。新アプリの cargo clippy --locked --all-targets -- -D warnings 成功。旧版には未使用依存の Cargo 警告が残る。
- Docker Desktop の Compose 5.3.0（v2形式）で新規プロジェクト renge-grktdo-final。config -q、build app、空の SQLite へ migrate --force 9件、管理者 CLI、up --wait、サンプル、アプリ更新と再起動を確認。JSON の request_id はヘッダーと一致、検証用クエリとパスワードはログに含まれず。renge:remind の2プロセス同時実行でテスト記録は1件、未所属者は拒否。
- SQLite .backup を renge-grktdo-restore の新規ボリュームに復元。再起動前後・バックアップ・復元先で integrity_check=ok、foreign_key_check 0件。行事11、タスク11、参加者2、所属3、履歴6、適用4、テスト記録1で一致。Chrome 1280px・390px で復元後のログイン、名簿、入金済み、チェック状態も確認。検証用コンテナは停止、ボリュームは維持。既存の .env・実データ不使用。
- 受入確認は README の task dev と新しい管理者作成から。実 Google OAuth、LINE 実送信、実資料、実 VPS・公開証明書・実データ移行は未検証・対象外。AI候補は端末内の小規模な分類器で、日付付きテキストのみ。運用前に自道院の権限・締切運用と通知方針を確認する。
