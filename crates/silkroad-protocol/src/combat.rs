use crate::combat::SkillCastType::Attack;
// 1.696 skill target and result bit 8 use signed integral offsets, unlike movement.
#[derive(Deserialize, Serialize, ByteSize, Copy, Clone, Debug, PartialEq)]
pub struct SkillPoint {
    pub region: u16,
    pub x: i32,
    pub y: i32,
    pub z: i32,
}
use bytes::BytesMut;
use skrillax_packet::Packet;
use skrillax_serde::__internal::byteorder::{LittleEndian, ReadBytesExt};
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;
use std::fmt::{Display, Formatter};
use std::io::Read;

#[derive(Deserialize, Serialize, ByteSize, Copy, Clone, Debug)]
pub enum ActionTarget {
    #[silkroad(value = 0)]
    None,
    #[silkroad(value = 1)]
    Entity(u32),
    #[silkroad(value = 2)]
    Area(SkillPoint),
}

impl Display for ActionTarget {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            ActionTarget::None => write!(f, "None"),
            ActionTarget::Entity(id) => write!(f, "Entity({id})"),
            ActionTarget::Area(loc) => write!(f, "Location({loc:?})"),
        }
    }
}

impl ActionTarget {
    pub fn self_target() -> Self {
        ActionTarget::Entity(0)
    }

    /// The token of a link that `DoActionType::read_from` took for a target:
    /// one whose lowest byte is 1, followed by the closing zero.
    pub fn link_token(&self) -> Option<u32> {
        match *self {
            ActionTarget::Entity(id) if id >> 24 == 0 => Some(id << 8 | 1),
            _ => None,
        }
    }
}

/// Written and read by hand, because 5 has two forms.
#[derive(Copy, Clone, Debug)]
pub enum DoActionType {
    Attack { target: ActionTarget },
    PickupItem { target: ActionTarget },
    Trace { target: ActionTarget },
    UseSkill { ref_id: u32, target: ActionTarget },
    CancelBuff { ref_id: u32, target: ActionTarget },
    /// The 1.696 client names a link (`lnks`) by the token of its buff and
    /// closes with a zero (00D3D180, called from 00B82BAC).
    CancelLink { ref_id: u32, token: u32 },
}

impl DoActionType {
    fn parts(&self) -> (u8, Option<u32>, Option<u32>, ActionTarget) {
        match *self {
            DoActionType::Attack { target } => (1, None, None, target),
            DoActionType::PickupItem { target } => (2, None, None, target),
            DoActionType::Trace { target } => (3, None, None, target),
            DoActionType::UseSkill { ref_id, target } => (4, Some(ref_id), None, target),
            DoActionType::CancelBuff { ref_id, target } => (5, Some(ref_id), None, target),
            DoActionType::CancelLink { ref_id, token } => (5, Some(ref_id), Some(token), ActionTarget::None),
        }
    }
}

impl ByteSize for DoActionType {
    fn byte_size(&self) -> usize {
        let (_, ref_id, token, target) = self.parts();
        1 + 4 * [ref_id, token].iter().flatten().count() + target.byte_size()
    }
}

impl Serialize for DoActionType {
    fn write_to(&self, writer: &mut BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        let (kind, ref_id, token, target) = self.parts();
        kind.write_to(writer, ctx)?;
        for word in [ref_id, token].into_iter().flatten() {
            word.write_to(writer, ctx)?;
        }
        target.write_to(writer, ctx)
    }
}

impl Deserialize for DoActionType {
    fn read_from<T: Read + ReadBytesExt>(reader: &mut T, ctx: &SerdeContext) -> Result<Self, SerializationError> {
        Ok(match reader.read_u8()? {
            1 => DoActionType::Attack { target: ActionTarget::read_from(reader, ctx)? },
            2 => DoActionType::PickupItem { target: ActionTarget::read_from(reader, ctx)? },
            3 => DoActionType::Trace { target: ActionTarget::read_from(reader, ctx)? },
            4 => DoActionType::UseSkill {
                ref_id: reader.read_u32::<LittleEndian>()?,
                target: ActionTarget::read_from(reader, ctx)?,
            },
            5 => {
                let ref_id = reader.read_u32::<LittleEndian>()?;
                // Nothing in the packet tells the two forms apart but the length.
                let mut rest = Vec::new();
                reader.take(16).read_to_end(&mut rest)?;
                match rest[..] {
                    [a, b, c, d, 0] if a != 1 => {
                        DoActionType::CancelLink { ref_id, token: u32::from_le_bytes([a, b, c, d]) }
                    },
                    _ => DoActionType::CancelBuff { ref_id, target: ActionTarget::read_from(&mut &rest[..], ctx)? },
                }
            },
            unknown => return Err(SerializationError::UnknownVariation(unknown.into(), "DoActionType")),
        })
    }
}

#[derive(Deserialize, Copy, Clone, Packet, Debug, Serialize, ByteSize)]
#[packet(opcode = 0x7074)]
pub enum PerformAction {
    #[silkroad(value = 1)]
    Do(DoActionType),
    #[silkroad(value = 2)]
    Stop,
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Debug)]
pub enum DoActionResponseCode {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 3)]
    Failure(u16),
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Debug, Packet)]
#[packet(opcode = 0xB074)]
pub enum PerformActionResponse {
    #[silkroad(value = 1)]
    Do(DoActionResponseCode),
    #[silkroad(value = 2)]
    Stop(PerformActionError),
}

#[derive(Serialize, ByteSize, Clone, Debug)]
pub struct DamageContent {
    pub damage_instances: u8,
    pub entities: Vec<PerEntityDamage>,
}

#[derive(Copy, Clone)]
struct DamageInstances(u8);

impl Deserialize for DamageContent {
    fn read_from<T: Read + ReadBytesExt>(reader: &mut T, ctx: &SerdeContext) -> Result<Self, SerializationError>
    where
        Self: Sized,
    {
        let damage_instances = reader.read_u8()?;
        ctx.set(DamageInstances(damage_instances));
        let length = reader.read_u8()?;
        let mut entities = Vec::with_capacity(length.into());
        for _i in 0..length {
            let per_entity = PerEntityDamage::read_from(reader, ctx)?;
            entities.push(per_entity);
        }
        ctx.unset::<DamageInstances>();

        Ok(DamageContent {
            damage_instances,
            entities,
        })
    }
}

#[derive(Clone, Debug)]
pub struct PerEntityDamage {
    pub target: u32,
    pub damage: Vec<SkillPartDamage>,
}

impl ByteSize for PerEntityDamage {
    fn byte_size(&self) -> usize {
        4 + self.damage.iter().map(|d| d.byte_size()).sum::<usize>()
    }
}

impl Serialize for PerEntityDamage {
    fn write_to(&self, writer: &mut BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.target.write_to(writer, ctx)?;
        for damage in &self.damage {
            damage.write_to(writer, ctx)?;
        }
        Ok(())
    }
}

impl Deserialize for PerEntityDamage {
    fn read_from<T: Read + ReadBytesExt>(reader: &mut T, ctx: &SerdeContext) -> Result<Self, SerializationError>
    where
        Self: Sized,
    {
        let target = reader.read_u32::<LittleEndian>()?;
        let size = ctx.get::<DamageInstances>().map(|instances| instances.0).unwrap_or(0);
        let mut damage = Vec::with_capacity(size.into());
        for _i in 0..size {
            let per_entity = SkillPartDamage::read_from(reader, ctx)?;
            damage.push(per_entity);
        }

        Ok(PerEntityDamage { target, damage })
    }
}

#[derive(Serialize, ByteSize, Copy, Clone, Deserialize, Debug)]
pub enum DamageKind {
    #[silkroad(value = 1)]
    Standard,
    #[silkroad(value = 2)]
    Critical,
}

#[derive(Serialize, ByteSize, Copy, Clone, Deserialize, Debug)]
pub struct DamageValue {
    pub kind: DamageKind,
    pub amount: u32,
    pub unknown: u16,
    // 0x0
    pub unknown_2: u8, // 0x0
}

impl DamageValue {
    pub fn new(kind: DamageKind, amount: u32) -> Self {
        Self {
            kind,
            amount,
            unknown: 0,
            unknown_2: 0,
        }
    }
}

// Maybe this should be a bitflag instead?
#[derive(Serialize, ByteSize, Copy, Clone, Deserialize, Debug)]
pub enum SkillPartDamage {
    #[silkroad(value = 0)]
    Default(DamageValue),
    #[silkroad(value = 1)]
    Damage(DamageValue),
    #[silkroad(value = 0x02)]
    Block,
    #[silkroad(value = 0x04)]
    /// The client slides the victim to this place (01052933), as for a push.
    KnockDown(DamageValue, SkillPoint),
    #[silkroad(value = 0x05)]
    Knockback(DamageValue, SkillPoint),
    #[silkroad(value = 0x80)]
    KillingBlow(DamageValue),
    #[silkroad(value = 0x08)]
    Abort,
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub enum PerformActionError {
    #[silkroad(value = 0x00)]
    Completed,
    #[silkroad(value = 0x01)]
    Obstacle,
    #[silkroad(value = 0x03)]
    NotLearned,
    #[silkroad(value = 0x04)]
    InsufficientMP,
    #[silkroad(value = 0x05)]
    Cooldown,
    #[silkroad(value = 0x06)]
    InvalidTarget,
    #[silkroad(value = 0x07)]
    InvalidDistance,
    #[silkroad(value = 0x0C)]
    BuffsIntersect,
    #[silkroad(value = 0x0D)]
    InvalidWeapon,
    #[silkroad(value = 0x0E)]
    InsufficientAmmunition,
    #[silkroad(value = 0x0F)]
    WeaponBroken,
    #[silkroad(value = 0x10)]
    ObstacleInPath,
    #[silkroad(value = 0x11)]
    Untargetable,
    #[silkroad(value = 0x13)]
    InsufficientHP,
    /// Temporary untouchable state, including the fortress variant (0x3020).
    #[silkroad(value = 0x20)]
    Untouchable,
    /// "This skill cannot be used in battle." (00CDDAB3, code 0x3028)
    #[silkroad(value = 0x28)]
    InBattle,
    /// "Can only be used within music play area" (client 00CDD5A0, code 0x3032).
    #[silkroad(value = 0x32)]
    NoMusic,
    /// "Cannot use the selected skill while transformed" (UIIT_STT_EU_BAN_TRANS_SKILL, code 0x3030).
    #[silkroad(value = 0x30)]
    Transformed,
    /// The same "in the berserk state" (UIIT_STT_EU_BAN_HAWN_TRANS).
    #[silkroad(value = 0x31)]
    Berserk,
    /// "This skill can only be used on general monsters".
    #[silkroad(value = 0x33)]
    OnlyGeneralMonsters,
    /// "The level of the target is too high".
    #[silkroad(value = 0x35)]
    TargetLevel,
    /// "Cannot be used when you or the opponent is under job or free battle or
    /// murderer state" (UIIT_SKILL_USE_FAIL_DUPLICATE).
    #[silkroad(value = 0x39)]
    Conflict,
    /// Only the structures of the defenders can be attacked, for a defender (code 0x303f).
    #[silkroad(value = 0x3F)]
    OwnStructure,
    /// The towers still stand (code 0x3040).
    #[silkroad(value = 0x40)]
    TowersStand,
    /// Structures can be attacked during the war only (code 0x3041).
    #[silkroad(value = 0x41)]
    NotInWar,
    /// The seal of the heart is not broken yet (code 0x3046).
    #[silkroad(value = 0x46)]
    SealHolds,
    /// "Flag carrier cannot attack or use skills" (code 0x3048).
    #[silkroad(value = 0x48)]
    FlagCarrier,
    /// "Cannot be used in the current situation".
    #[silkroad(value = 0x49)]
    NotNow,
    /// "It can be used only while a player plays music" (code 0x3057).
    #[silkroad(value = 0x57)]
    NoOwnMusic,
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug)]
pub enum ActionType {
    #[silkroad(value = 0)]
    None,
    #[silkroad(value = 1)]
    Attack { damage: DamageContent },
    #[silkroad(value = 8)]
    Teleport { destination: SkillPoint },
    /// The client reads this byte as flags (00A211A0): 1 brings a blow, 8 a place
    /// to dash to, in this order. The charge of the warrior has both.
    #[silkroad(value = 9)]
    Charge { damage: DamageContent, destination: SkillPoint },
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Debug)]
pub enum SkillCastType {
    #[silkroad(value = 0)]
    Buff,
    #[silkroad(value = 2)]
    Attack,
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Packet, Debug)]
#[packet(opcode = 0xB070)]
pub enum PerformActionUpdate {
    #[silkroad(value = 1)]
    Success {
        cast_type: SkillCastType,
        unknown: u8, // 0x30
        skill_id: u32,
        source: u32,
        instance: u32,
        unknown_4: u32, // (0x27ef2b , 0x47c1f) 261713 0?
        target: u32,
        unknown_5: u8,
        kind: ActionType,
    },
    #[silkroad(value = 2)]
    // 1.696 reads a little-endian two-byte skill message ID (0x30xx).
    Failure(PerformActionError, u8),
}

// v1.696 0xDCFF70 -> 0x1052F70 resumes a prepared skill by instance.
// Unlike the B070 start, this payload has no caster, skill id or target flags.
#[derive(Serialize, ByteSize, Deserialize, Clone, Packet, Debug)]
#[packet(opcode = 0xB071)]
pub enum SkillRelease {
    #[silkroad(value = 1)]
    Success { instance: u32, target: u32, kind: ActionType },
    #[silkroad(value = 2)]
    Failure { error: u16, instance: u32 },
}

/// Damage without an attack that shows it, for example from a trap (reader 00DCE390). The client
/// has five more kinds, which nothing here uses. Bit 80h of the flags also plays the death of the
/// target, which has its own message here.
#[derive(Serialize, ByteSize, Deserialize, Clone, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0xB0BC)]
pub enum LooseDamage {
    /// Only the number. The client reads the first field and never uses it.
    #[silkroad(value = 1)]
    Number { unused: u32, flags: u8, target: u32, hits: Vec<LooseHit> },
    /// The number and SKILL_EU_WARLOCK_BLOODA_EXPLOSION_A.
    #[silkroad(value = 4)]
    BloodyTrap { flags: u8, target: u32, amount: u16 },
}

/// Three bytes, the low one first.
#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct LooseHit {
    low: u16,
    high: u8,
}

impl LooseHit {
    pub fn new(amount: u32) -> Self {
        let amount = amount.min(0xFF_FFFF);
        Self { low: amount as u16, high: (amount >> 16) as u8 }
    }
}

impl LooseDamage {
    pub fn number(target: u32, amount: u32) -> Self {
        Self::Number { unused: 0, flags: 0, target, hits: vec![LooseHit::new(amount)] }
    }

    pub fn bloody_trap(target: u32, amount: u32) -> Self {
        Self::BloodyTrap { flags: 0, target, amount: amount.min(u16::MAX.into()) as u16 }
    }
}

#[test]
fn loose_damage_has_the_fields_that_the_client_reads() {
    use crate::codec_test::exact;
    exact(0xB0BC, LooseDamage::number(0x0102, 0x01_E240), &[1, 0, 0, 0, 0, 0, 2, 1, 0, 0, 1, 0x40, 0xE2, 1]);
    exact(0xB0BC, LooseDamage::bloody_trap(0x0102, 350), &[4, 0, 2, 1, 0, 0, 0x5E, 1]);
    assert_eq!(LooseDamage::number(7, u32::MAX), LooseDamage::number(7, 0xFF_FFFF));
    assert_eq!(LooseDamage::bloody_trap(7, 70_000), LooseDamage::bloody_trap(7, 65_535));
}

// 0xB074 byte 1 is the outstanding action count, not a skill error.
// The official client resets its pending flag only when that count is below two.
pub fn rejected_action(error: PerformActionError) -> (PerformActionUpdate, PerformActionResponse) {
    (
        PerformActionUpdate::Failure(error, 0x30),
        PerformActionResponse::Stop(PerformActionError::Completed),
    )
}

impl PerformActionUpdate {
    pub fn success(skill_id: u32, source: u32, target: u32, instance: u32, kind: ActionType) -> Self {
        PerformActionUpdate::Success {
            cast_type: Attack,
            unknown: 0x30,
            skill_id,
            source,
            instance,
            // Verified in sro_client.exe v1.696 (0x00DCF35B -> 0x00A26650/0x00A10B7C):
            // `target` is read into [skill+0xB8] for aiming/facing; `unknown_4` populates a timer field.
            unknown_4: 0,
            target,
            unknown_5: 1,
            kind,
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub struct DidLevelUp;

#[derive(Deserialize, Serialize, ByteSize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x3056)]
pub struct ReceiveExperience {
    /// Unique ID of the entity that provided the experience
    pub exp_origin: u32,
    /// The amount of experience points. The client reads it as signed: a loss is
    /// `-n as u64` (00DDBCD4, "[%I64d] experience points lost").
    pub experience: u64,
    /// the amount of skill experience points
    pub sp: u64,
    // Some kind of flag for reading additional data (either 4 or 8 bytes)
    pub unknown: u8,
    #[silkroad(when = "(unknown & 0x0F) == 1")]
    pub bonus_exp: Option<u32>,
    /// If the player reached a new level thanks to this experience and what the new level is.
    /// Verified in sro_client.exe v1.696 (0x00DDB8F9..0x00DDB952): when `((unknown >> 4) & 0x0F) == 1`,
    /// the client reads TWO consecutive `u32` values (`[ebp-0x144]` and `[ebp-0x154]`), branching on
    /// `level_up_param == 0` for the normal level-up notification.
    #[silkroad(when = "((unknown >> 4) & 0x0F) == 1")]
    pub new_level: Option<u32>,
    #[silkroad(when = "((unknown >> 4) & 0x0F) == 1")]
    pub level_up_param: Option<u32>,
    /// The free stat points after the new level. The client looks at no flag here: it adds the
    /// experience itself and reads this when the sum reaches the next level (00DDBA99, 00DDBADD).
    /// The server sets the flag above for the same gains.
    #[silkroad(when = "((unknown >> 4) & 0x0F) == 1")]
    pub stat_points: Option<u16>,
}

pub trait CombatPacketRegistryExt {
    fn register_combat_packets(self) -> Self;
}

impl CombatPacketRegistryExt for PacketRegistryBuilder {
    fn register_combat_packets(self) -> Self {
        self.register::<PerformAction>()
            .register::<PerformActionResponse>()
            .register::<PerformActionUpdate>()
            .register::<SkillRelease>()
            .register::<LooseDamage>()
            .register::<ReceiveExperience>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::BytesMut;

    #[test]
    fn phantom_walk_uses_integer_locations_in_both_directions() {
        let ctx = SerdeContext::default();
        let point = SkillPoint { region: 25254, x: 461, y: 77, z: 566 };
        let wire = [0xa6, 0x62, 205, 1, 0, 0, 77, 0, 0, 0, 54, 2, 0, 0];
        let mut request = vec![1, 4, 8, 5, 0, 0, 2];
        request.extend_from_slice(&wire);
        let mut input = &request[..];
        assert!(matches!(PerformAction::read_from(&mut input, &ctx).unwrap(),
            PerformAction::Do(DoActionType::UseSkill { ref_id: 1288, target: ActionTarget::Area(p) }) if p == point));
        assert!(input.is_empty());
        let mut bytes = BytesMut::new();
        let result = ActionType::Teleport { destination: point };
        result.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(bytes.len(), result.byte_size());
        assert_eq!(bytes[0], 8);
        assert_eq!(&bytes[1..], &wire);
    }

    #[test]
    fn a_knockdown_carries_the_place_of_the_victim_before_the_next_hit() {
        let ctx = SerdeContext::default();
        let place = SkillPoint { region: 0x60a8, x: 985, y: -10, z: 1310 };
        let hit = SkillPartDamage::KnockDown(DamageValue::new(DamageKind::Critical, 30), place);
        let mut bytes = BytesMut::new();
        hit.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(bytes.len(), hit.byte_size());
        assert_eq!(bytes.as_ref(), &[
            4, 2, 30, 0, 0, 0, 0, 0, 0,
            0xa8, 0x60, 0xd9, 3, 0, 0, 0xf6, 0xff, 0xff, 0xff, 0x1e, 5, 0, 0,
        ]);
        SkillPartDamage::Block.write_to(&mut bytes, &ctx).unwrap();
        let mut input = &bytes[..];
        assert!(matches!(SkillPartDamage::read_from(&mut input, &ctx).unwrap(),
            SkillPartDamage::KnockDown(v, p) if p == place && v.amount == 30));
        assert!(matches!(SkillPartDamage::read_from(&mut input, &ctx).unwrap(), SkillPartDamage::Block));
        assert!(input.is_empty());
    }

    #[test]
    fn knockback_carries_the_landing_before_the_next_hit() {
        let ctx = SerdeContext::default();
        let point = SkillPoint { region: 0x60a8, x: 1330, y: -23, z: 1004 };
        let value = DamageValue::new(DamageKind::Standard, 30);
        let hit = SkillPartDamage::Knockback(value, point);
        let mut bytes = BytesMut::new();
        hit.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(bytes.len(), hit.byte_size());
        assert_eq!(bytes.as_ref(), &[
            5, 1, 30, 0, 0, 0, 0, 0, 0,
            0xa8, 0x60, 0x32, 5, 0, 0, 0xe9, 0xff, 0xff, 0xff, 0xec, 3, 0, 0,
        ]);
        SkillPartDamage::Block.write_to(&mut bytes, &ctx).unwrap();
        let mut input = &bytes[..];
        assert!(matches!(SkillPartDamage::read_from(&mut input, &ctx).unwrap(),
            SkillPartDamage::Knockback(v, p) if p == point && v.amount == 30));
        assert!(matches!(SkillPartDamage::read_from(&mut input, &ctx).unwrap(), SkillPartDamage::Block));
        assert!(input.is_empty());
    }

    #[test]
    fn a_charge_brings_the_blow_and_then_the_place() {
        let ctx = SerdeContext::default();
        let destination = SkillPoint { region: 25254, x: 461, y: 77, z: 566 };
        let content = || DamageContent { damage_instances: 1, entities: vec![] };
        let write = |kind: ActionType| {
            let mut bytes = BytesMut::new();
            kind.write_to(&mut bytes, &ctx).unwrap();
            assert_eq!(bytes.len(), kind.byte_size());
            bytes.to_vec()
        };
        let (blow, dash) = (write(ActionType::Attack { damage: content() }), write(ActionType::Teleport { destination }));
        assert_eq!(write(ActionType::Charge { damage: content(), destination }), [&[1 | 8], &blow[1..], &dash[1..]].concat());
    }

    #[test]
    fn a_link_is_cancelled_by_its_token_and_everything_else_by_its_skill() {
        let ctx = SerdeContext::default();
        let read = |tail: &[u8]| {
            let bytes = [&[1, 5, 0x2c, 0x1c, 0, 0][..], tail].concat();
            let mut input = &bytes[..];
            let action = PerformAction::read_from(&mut input, &ctx).unwrap();
            assert!(input.is_empty());
            match action {
                PerformAction::Do(action) => action,
                PerformAction::Stop => unreachable!(),
            }
        };
        use DoActionType::*;
        assert!(matches!(read(&[0]), CancelBuff { ref_id: 7212, target: ActionTarget::None }));
        for token in [0x0102u32, 0x0200, 0x45, 0x0304_0506] {
            let tail = [&token.to_le_bytes()[..], &[0]].concat();
            assert!(matches!(read(&tail), CancelLink { ref_id: 7212, token: t } if t == token), "{token:x}");
        }
        // The Rust client names a target instead. A token can look the same.
        let CancelBuff { target, .. } = read(&[1, 11, 0, 0, 0]) else { panic!("not a target") };
        assert!(matches!(target, ActionTarget::Entity(11)));
        assert_eq!((target.link_token(), ActionTarget::None.link_token()), (Some(0x0b01), None));
        let mut bytes = BytesMut::new();
        CancelLink { ref_id: 7212, token: 0x45 }.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(bytes.as_ref(), [5, 0x2c, 0x1c, 0, 0, 0x45, 0, 0, 0, 0]);
        for (action, wire) in [
            (Attack { target: ActionTarget::Entity(9) }, &[1, 1, 9, 0, 0, 0][..]),
            (PickupItem { target: ActionTarget::Entity(9) }, &[2, 1, 9, 0, 0, 0]),
            (Trace { target: ActionTarget::Entity(9) }, &[3, 1, 9, 0, 0, 0]),
            (UseSkill { ref_id: 7, target: ActionTarget::None }, &[4, 7, 0, 0, 0, 0]),
            (CancelBuff { ref_id: 7, target: ActionTarget::Entity(9) }, &[5, 7, 0, 0, 0, 1, 9, 0, 0, 0]),
        ] {
            bytes.clear();
            action.write_to(&mut bytes, &ctx).unwrap();
            assert_eq!((bytes.as_ref(), action.byte_size()), (wire, wire.len()));
            let read = DoActionType::read_from(&mut &bytes[..], &ctx).unwrap();
            assert_eq!(format!("{read:?}"), format!("{action:?}"));
        }
    }

    #[test]
    fn rejected_cast_reports_reason_and_releases_action() {
        use PerformActionError::*;
        let ctx = SerdeContext::default();
        for (reason, code) in [(InsufficientMP, 4), (Cooldown, 5), (NotLearned, 3),
            (InvalidTarget, 6), (InvalidDistance, 7), (InvalidWeapon, 13),
            (InsufficientAmmunition, 14), (WeaponBroken, 15), (InsufficientHP, 19)] {
            let (error, release) = rejected_action(reason);
            let mut data = BytesMut::new();
            error.write_to(&mut data, &ctx).unwrap();
            assert_eq!(&data[..], &[2, code, 0x30]);
            assert_eq!(data.len(), error.byte_size());
            let mut input = &data[..];
            assert!(matches!(PerformActionUpdate::read_from(&mut input, &ctx).unwrap(),
                PerformActionUpdate::Failure(_, 0x30)));
            assert!(input.is_empty());
            data.clear();
            release.write_to(&mut data, &ctx).unwrap();
            assert_eq!(&data[..], &[2, 0]);
            assert_eq!(data.len(), release.byte_size());
        }
    }

    #[test]
    fn receive_experience_level_up_ends_with_the_stat_points() {
        let ctx = SerdeContext::default();
        let pkt = ReceiveExperience {
            exp_origin: 42,
            experience: 120,
            sp: 105,
            unknown: 0x10,
            bonus_exp: None,
            new_level: Some(2),
            level_up_param: Some(0),
            stat_points: Some(6),
        };
        let mut buf = BytesMut::new();
        pkt.write_to(&mut buf, &ctx).unwrap();
        // 4 (origin) + 8 (exp) + 8 (sp) + 1 (flag) + 4 (new_level) + 4 (level_up_param) + 2 (stat_points) = 31 bytes
        assert_eq!(buf.len(), 31);
        assert_eq!(buf[29..], [6, 0]);
        assert_eq!(pkt.byte_size(), 31);

        let mut slice = &buf[..];
        let decoded = ReceiveExperience::read_from(&mut slice, &ctx).unwrap();
        assert_eq!(decoded.exp_origin, 42);
        assert_eq!(decoded.new_level, Some(2));
        assert_eq!(decoded.level_up_param, Some(0));
        assert_eq!(decoded.stat_points, Some(6));
    }
}
