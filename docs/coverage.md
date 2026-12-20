# 機能別の検証範囲と次の課題

[技術資料](README.md) / [利用者向けの試行手順](https://github.com/rinotc/renge/wiki/試行)

基準は [PR #3 の統合内容](https://github.com/rinotc/renge/commit/878f49963fdb231bcec6267e6d2c5da358f371f0)。検証済みは記載した条件での結果を指す。実機・外部サービス・実データの検証とは分けて扱う。

|対象|状態と確認した範囲|根拠|
|---|---|---|
|移行・回帰|🟢 行事、参加者、出欠、入力拒否、部分更新。架空データの取込、再実行拒否、ロールバック|[回帰](../apps/renge/tests/regression.rs)・[取込](../apps/renge/tools/test_import.py)|
|Phase 1 認証・所属|🟢 ログイン、団体切替、兼籍、無効化、権限変更、別団体の ID 拒否|[認証](../apps/renge/tests/auth.rs)・[所属](../apps/renge/tests/tenancy.rs)|
|Phase 1 年間運営|🟢 年度境界、月末、役割、複製、固定・完了期限の保護|[暦](../domains/event/src/calendar.rs)・[年度更新](../apps/renge/tests/operations.rs)|
|Phase 2 引き継ぎ|🟢 担当交代、前回参照、手順チェック、改善案の雛形反映|[引き継ぎ](../apps/renge/tests/handover.rs)|
|Phase 3 名簿|🟢 本人回答、重複拒否、締切、入金権限、名簿非表示|[申込](../apps/renge/tests/registration.rs)|
|Phase 3 通知|🟡 未回答の名簿行に対するテスト記録、並行実行時の重複防止、LINE の HTTP 模擬試験。自動実行は未設定|[処理](../apps/renge/src/usecases/registration.rs)・[実装記録](implementation-status.md)|
|Phase 4 団体間共有|🟢 申請・承認、許可項目の取込、合同日程と人数、第三団体の拒否、解除|[共有](../apps/renge/tests/sharing.rs)|
|資料からの候補|🟡 年を含む日付付きテキストを端末内で分類し、利用者が確認する範囲|[候補抽出](../apps/renge/tests/candidates.mjs)|
|ローカル運用|🟢 新規 Compose、再起動、別ボリューム復元、Chrome 1280px・390px|[受入記録](implementation-status.md)|
|外部環境|🟠 Google OAuth 実接続、実 VPS と公開 TLS、実データ移行、iPhone 実機は未検証|[設定・復旧](../apps/renge/OPERATIONS.md)|
|追加要望の候補|⚪ 所属外向け公開申込、LINE の実配信経路、PDF・画像の直接取込は未提供|必要性と情報の扱いを試行後に判断|

## 再検証の手順

1. [初回起動](../README.md) を参照し、新規環境を用意する。既存 DB、既存の環境ファイル、運用アカウントを試験に使わない。
2. ルートで `task ci`。整形、旧 workspace の check、新アプリの Clippy、Rust と Node のテストが対象。PR #3 の修正時は旧 Rust 37件、新 Rust 9件、Node 1件が成功。旧 workspace の未使用依存警告が残る。
3. DB 取込、Compose、ブラウザー操作は別試験。[運用手順](../apps/renge/OPERATIONS.md) の架空データと復元手順を使い、団体別に件数と親子関係を照合する。
4. [試行チェックリスト](https://github.com/rinotc/renge/wiki/試行) を PC とスマホで実施。特に兼籍者の古いフォーム、権限変更後の名簿、複製時の未割当を確認する。

## 優先して判断すること

1. **自道院での試行**　後任が口頭説明なしで合宿を準備できるか確認する。複製後の担当漏れや日程未確定の見落としを記録する。
2. **実運用の準備**　名簿の利用範囲と保管期間、復元担当者、バックアップ頻度、外部認証の必要性を決める。依存関係の警告を対象バージョンと照合する。
3. **通知と共有の拡張**　未回答者をどう名簿に載せるか、連絡先と同意をどう管理するかを決め、テスト記録と実配信を明確に分ける。外部配信を有効にする変更は別途レビューする。
