use num_enum_derive::{IntoPrimitive, TryFromPrimitive};

#[derive(Debug, IntoPrimitive, TryFromPrimitive, Copy, Clone, Eq, Hash, PartialOrd, PartialEq)]
#[repr(u8)]
pub enum EquipmentSlot {
    HeadArmor = 0,
    ChestArmor = 1,
    ShoulderArmor = 2,
    WristArmor = 3,
    LegArmor = 4,
    FootArmor = 5,
    Weapon = 6,
    SecondaryWeapon = 7,
    Special = 8,
    Earring = 9,
    Necklace = 10,
    LeftRing = 11,
    RightRing = 12,
    Extra13 = 13,
    Extra14 = 14,
    Extra15 = 15,
    Extra16 = 16,
}
