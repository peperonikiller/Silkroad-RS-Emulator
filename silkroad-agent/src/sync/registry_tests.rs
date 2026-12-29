use super::{OtherUpdate, SelfUpdate};
use skrillax_packet::Packet;
use skrillax_stream::packet::SerdeContext;
use skrillax_stream::stream::{DynamicPacket, OutStreamError};

/// The registry has one encoder for each opcode. A packet of another type is
/// dropped with a line in the log, and a test without a socket never notices.
/// The encoder names its own type when it gets a wrong one.
fn has_encoder<T: Packet, U>(_: fn(T) -> U) -> Result<(), String> {
    let wrong = DynamicPacket::from_value(T::ID, ());
    match crate::net::agent_packet_registry().encode(wrong, &SerdeContext::default()) {
        Err(OutStreamError::DynamicPacketType(found)) if found.expected == std::any::type_name::<T>() => Ok(()),
        other => Err(format!("{} ({:04x}): {:?}", T::NAME, T::ID, other.err())),
    }
}

/// The match keeps the list complete: a new variant does not compile without it.
macro_rules! check_every {
    ($updates:ident: $($kind:ident),* $(,)?) => {{
        let _complete = |update: $updates| match update { $($updates::$kind(_) => {},)* };
        [$(has_encoder($updates::$kind)),*].into_iter().filter_map(Result::err).collect::<Vec<_>>()
    }};
}

#[test]
fn every_update_has_an_encoder_of_its_own_type() {
    let own = check_every!(SelfUpdate:
        PersonalStatus, EntityBarsUpdate, CharacterPointsUpdate, CharacterEquipmentUpdate, CharacterEquipmentRemove, ReceiveExperience,
        LevelUpEffect, CharacterStatsMessage, EntityMovementInterrupt, PlayerMovementResponse, EntityUpdateState,
        PlayerPickupAnimation, LevelUpMasteryResponse, PerformActionUpdate, SkillRelease, LooseDamage, PerformActionResponse,
        ChangeSpeed, BuffAdded, SingleBuffRemoved, LookChanged, FormTaken, FreePvpReply, CountdownStart, CountdownCancel, BerserkLevelUpdate);
    let others = check_every!(OtherUpdate:
        MedicineSeen, MonsterCaptured, EntityBarsUpdate, CharacterEquipmentUpdate, CharacterEquipmentRemove, LevelUpEffect, EntityMovementInterrupt,
        PlayerMovementResponse, EntityUpdateState, PlayerPickupAnimation, PerformActionUpdate, SkillRelease, LooseDamage,
        ChangeSpeed, BuffAdded, SingleBuffRemoved, LookChanged, FreePvpReply, CountdownStart, CountdownCancel, BerserkLevelUpdate);
    assert_eq!((own, others), (vec![], vec![]));
}
