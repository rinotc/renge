/// 参加者の出欠状況を表します。
///
/// 参加者が招待に返答したかどうか、または現在の出欠状況を管理するために使います。
/// 使いやすさと比較のため、`Clone`、`Copy`、`Debug`、`PartialEq`、`Eq` などの
/// 一般的なトレイトを実装しています。
///
/// 各バリアント:
/// - `Pending`: 参加者は招待にまだ返答していません。
/// - `Attending`: 参加者は招待を承諾し、参加します。
/// - `Declined`: 参加者は招待を辞退しました。
///
/// # 使用例
/// ```
/// use domains_event::participant::ParticipantAttendance;
///
/// let status = ParticipantAttendance::Pending;
///
/// match status {
///     ParticipantAttendance::Pending => println!("返答待ちです。"),
///     ParticipantAttendance::Attending => println!("参加予定です。"),
///     ParticipantAttendance::Declined => println!("招待を辞退しました。"),
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticipantAttendance {
    Pending,
    Attending,
    Declined,
}

impl ParticipantAttendance {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(Self::Pending),
            "attending" => Some(Self::Attending),
            "declined" => Some(Self::Declined),
            _ => None,
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Attending => "attending",
            Self::Declined => "declined",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ParticipantAttendance;

    #[test]
    fn parses_and_serializes_attendance_values() {
        for (value, attendance) in [
            ("pending", ParticipantAttendance::Pending),
            ("attending", ParticipantAttendance::Attending),
            ("declined", ParticipantAttendance::Declined),
        ] {
            assert_eq!(ParticipantAttendance::parse(value), Some(attendance));
            assert_eq!(attendance.value(), value);
        }
        assert_eq!(ParticipantAttendance::parse("unknown"), None);
    }
}
