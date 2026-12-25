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
}

#[derive(Deserialize, Serialize, ByteSize, Copy, Clone, Debug)]
pub enum DoActionType {
    #[silkroad(value = 1)]
    Attack { target: ActionTarget },
    #[silkroad(value = 2)]
    PickupItem { target: ActionTarget },
    #[silkroad(value = 3)]
    Trace { target: ActionTarget },
    #[silkroad(value = 4)]
    UseSkill { ref_id: u32, target: ActionTarget },
    #[silkroad(value = 5)]
    CancelBuff { ref_id: u32, target: ActionTarget },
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
    KnockDown(DamageValue),
    #[silkroad(value = 0x05)]
    Knockback(DamageValue),
    #[silkroad(value = 0x80)]
    KillingBlow(DamageValue),
    #[silkroad(value = 0x08)]
    Abort,
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Debug)]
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
    /// "Can only be used within music play area" (client 00CDD5A0, code 0x3032).
    #[silkroad(value = 0x32)]
    NoMusic,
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
    /// The amount of experience points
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
    fn receive_experience_level_up_writes_both_u32_fields() {
        let ctx = SerdeContext::default();
        let pkt = ReceiveExperience {
            exp_origin: 42,
            experience: 120,
            sp: 105,
            unknown: 0x10,
            bonus_exp: None,
            new_level: Some(2),
            level_up_param: Some(0),
        };
        let mut buf = BytesMut::new();
        pkt.write_to(&mut buf, &ctx).unwrap();
        // 4 (origin) + 8 (exp) + 8 (sp) + 1 (flag) + 4 (new_level) + 4 (level_up_param) = 29 bytes
        assert_eq!(buf.len(), 29);
        assert_eq!(pkt.byte_size(), 29);

        let mut slice = &buf[..];
        let decoded = ReceiveExperience::read_from(&mut slice, &ctx).unwrap();
        assert_eq!(decoded.exp_origin, 42);
        assert_eq!(decoded.new_level, Some(2));
        assert_eq!(decoded.level_up_param, Some(0));
    }
}
