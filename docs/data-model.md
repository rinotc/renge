# ER図とデータ辞書

[技術資料](README.md) / [構成と設計判断](architecture.md)

[9本のマイグレーション](../infra/sqlite/migration/src/migrations) がスキーマの基準。図では主要な親子関係を示し、主副担当や更新者の外部キーは表にまとめる。ユーザー、セッション、キャッシュの定義にはフレームワークのマクロを使う。

```mermaid
erDiagram
    users ||--o| google_accounts : links
    users ||--o{ memberships : joins
    organizations ||--o{ memberships : has
    organizations ||--o{ events : hosts
    organizations ||--o{ roles : defines
    organizations ||--o{ imports : receives
    memberships ||--o{ runs : confirms
    events ||--o{ tasks : requires
    tasks ||--o{ history : records
    events ||--o{ reviews : collects
    events ||--o{ participants : lists
    participants ||--o| applications : links
    memberships ||--o{ applications : answers
    participants ||--o{ reminders : tracks
    organizations ||--o| invitations : issues
    events ||--o{ shares : offers
    organizations ||--o{ shares : accepts
    shares ||--o{ shared_steps : contains
```

## キーと意味

org は団体、uid はユーザー、event は行事を指す。括弧内の列は組み合わせて一意になる。日付は東京の暦日、年度は開始年の整数。時刻がない場合は starts_at を空にできる。

|表|キー|主な列・役割|
|---|---|---|
|users|id|name、email、password。団体間で共通のアカウント|
|google_accounts|subject|uid も一意。事前に確認した外部 ID との対応|
|system_admins|uid|システム管理権限。団体所属とは独立|
|tenant_creations|org|システム管理画面での作成記録。actor、initial_admin、created_at（UTC）|
|organizations|id|name は一意|
|memberships|(org, uid)|role は admin / staff / viewer、active は 0 / 1。最後の有効な管理者を更新・削除トリガーでも保護|
|roles|(org, year, role)|年度役割ごとの leader、assistant。団体内の権限とは別|
|events|(org, id)|year、day、month、end_day、starts_at、status、kind、owner、note、source。外部・内部締切、支払期限、要項公開日も個別に保存|
|tasks|(org, event, id)|role、leader、assistant、anchor、offset_days、due、state、steps、checked、url。チェック済み行番号は JSON 配列|
|history|明示的な主キーなし|org、event、task、actor、leader、assistant、state、at。担当と進捗の記録。全項目の監査ログ用途には不足|
|reviews|(org, event, id)|body、actor、decision。審査待ちから採用または見送りへ|
|runs|(org, uid, nonce)|編集・複製で同じ確認操作が二重に適用されるのを防ぐ|
|participants|(org, event, id)|name、email、attendance、paid。未定・参加・欠席は pending / attending / declined。入金フラグは出欠と独立|
|applications|(org, event, uid)|(org, event, person) も一意。本人回答と名簿行を対応させる|
|reminders|(org, event, person, day)|東京日付単位。recipient は test-only 限定|
|invitations|org|code は一意、expires は失効時刻。団体間共有用|
|shares|id|(host, event, guest) も一意。mode、label、accepted、headcount、used で共有を管理|
|shared_steps|明示的な主キーなし|share、title、anchor、days。申請時点の限定した内容|
|imports|source|org、imported_at。現行ツールは legacy-postgres を使い、同じ DB への別団体の再取込も拒否|

## 変更するときに守ること

- 行事を参照する親子関係は (org, event) で照合する。名簿と申込の結合にはさらに参加者 ID を使う。担当者の組 (org, uid) が存在しても有効とは限らない。権限と有効状態は都度調べる。
- 年度役割を変更しても既存タスクは自動追従しない。一括変更を指定すると同年度・同役割で未完了の全タスクを再割当し、履歴を追加する。個別指定、雛形、中止行事も抽出条件から除外されない。
- イベント削除はタスクと履歴、振り返り、名簿と申込・テスト記録、共有と共有手順に連鎖する。events.source は複製元の参照用 ID で外部キーではない。元が消えても複製先は残り、前回参照はできなくなる。
- 共有解除で共有手順は消える。取り込んだ雛形は受取団体の独立した行事なので残る。取り消せない情報があるため、送信時の許可項目を広げる変更では [共有のテスト](../apps/renge/tests/sharing.rs) を更新する。

suspended_orgs は利用停止中の団体 ID を保持する。system_log はシステム管理の操作と対象を記録し、actor が NULL の場合は CLI を表す。既存の tenant_creations は移行時に履歴へ取り込む。

system_notices は全団体向けの見出し、本文、掲載日時、取り下げ日時を保持する。withdrawn_at が NULL の行だけを新しい順に表示する。
