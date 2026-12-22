use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x74DD)]
pub enum AttendanceRequest {
    #[silkroad(value = 1)]
    Calendar,
    #[silkroad(value = 2)]
    CheckIn,
    #[silkroad(value = 3)]
    Rewards,
    #[silkroad(value = 4)]
    GiftList { page: u32 },
    #[silkroad(value = 5)]
    ClaimGift { gift: u32, selection: u32 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB4DD)]
pub enum AttendanceResponse {
    #[silkroad(value = 1)]
    Calendar {
        first_year: u32,
        first_month: u32,
        #[silkroad(size = 4)]
        months: Vec<u32>,
    },
    #[silkroad(value = 2)]
    CheckIn { result: u8 },
    #[silkroad(value = 3)]
    Rewards {
        #[silkroad(size = 4)]
        items: Vec<u32>,
    },
    #[silkroad(value = 4)]
    GiftList {
        #[silkroad(size = 4)]
        gifts: Vec<AttendanceGift>,
    },
    #[silkroad(value = 5)]
    GiftResult { result: u8 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct AttendanceGift {
    pub name: String,
    pub value: u32,
}

/// Verified in sro_client.exe v1.696 (`0x00E05450`): toggles the Attendance HUD icon (`0xA5`).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x34E1)]
pub struct AttendanceIconToggle {
    pub enabled: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::BytesMut;
    use skrillax_serde::SerdeContext;

    #[test]
    fn attendance_icon_toggle_serializes_single_byte() {
        let ctx = SerdeContext::default();
        let mut buf = BytesMut::new();
        AttendanceIconToggle { enabled: true }.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[1u8]);
    }
}
