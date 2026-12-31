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
    /// Avatar hat, cell 0 of the avatar window.
    Extra13 = 13,
    /// Avatar dress, cell 1.
    Extra14 = 14,
    /// Avatar attachment, cell 2.
    Extra15 = 15,
    /// Devil's Spirit, cell 4.
    Extra16 = 16,
    /// The other avatar clothes such as flags, cell 3. It lies behind the bag
    /// because 13 to 16 are taken and saved bags start at 17.
    AvatarExtra = 0xFD,
    // The job equipment window of 1.696 has cells 0 to 10 of its own (00AEDAE5).
    // They are saved behind the bag, in the same order.
    JobHead = 0xF2,
    JobChest = 0xF3,
    JobShoulder = 0xF4,
    JobWrist = 0xF5,
    JobLeg = 0xF6,
    JobFoot = 0xF7,
    JobWeapon = 0xF8,
    JobEarring = 0xF9,
    JobNecklace = 0xFA,
    JobLeftRing = 0xFB,
    JobRightRing = 0xFC,
}
