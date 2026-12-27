//! Official Global 1.696. The client supplies the translated text for each boss.
use chrono::{TimeZone, Utc};
use silkroad_protocol::spawn::pack_client_server_time;
use silkroad_protocol::world::GameNotification;
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, SerdeContext, Serialize};

fn payload(notice: GameNotification) -> Vec<u8> {
    let mut bytes = bytes::BytesMut::new();
    notice.write_to(&mut bytes, &SerdeContext::default()).unwrap();
    assert_eq!(bytes.len(), notice.byte_size());
    bytes.to_vec()
}

#[test]
fn unique_notices_use_the_model_and_only_the_defeat_has_a_name() {
    // 00D9EEBE and 00D9F36A use the definition ID, not the live monster ID.
    assert_eq!(GameNotification::ID, 0x300c);
    assert_eq!(payload(GameNotification::uniquespawned(1954)), [5, 12, 0xa2, 7, 0, 0]);
    assert_eq!(
        payload(GameNotification::uniquekilled(1954, "Hero".into())),
        [6, 12, 0xa2, 7, 0, 0, 4, 0, b'H', b'e', b'r', b'o']
    );
}

#[test]
fn attendance_header_month_and_check_in_day_use_separate_clock_fields() {
    // 00DD870E unpacks the spawn clock. 00E376B4 selects the month,
    // while 00E3641F compares the day in the calendar grid.
    for (year, month, day) in [(2026, 12, 27), (2026, 12, 31), (2027, 1, 1), (2028, 2, 29)] {
        let time = Utc.with_ymd_and_hms(year, month, day, 23, 59, 59).unwrap();
        let word = pack_client_server_time(time);
        assert_eq!((word & 63) as i32 + 2000, year);
        assert_eq!((word >> 6) & 15, month);
        assert_eq!((word >> 10) & 31, day);
    }
}
