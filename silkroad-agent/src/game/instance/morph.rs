//! The Morph Stones of a battlefield (759D). Whoever has one selected and says yes becomes the
//! monster of the stone for 15 minutes and gets its two attacks. See docs/systems/transformations.md.
use super::{Instances, Stage};
use crate::agent::goal::GoalTracker;
use crate::agent::state::Dead;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::GameEntity;
use crate::ext::ActionIdCounter;
use crate::game::disguise;
use crate::game::recovery::Recovery;
use crate::game::target::{Target, MAX_TARGET_DISTANCE};
use crate::input::PlayerInputEvent;
use crate::sync::SynchronizationCollector;
use crate::world::WorldData;
use bevy::prelude::*;
use silkroad_data::skilldata::RefSkillData;
use silkroad_game_base::SpawningState;
use silkroad_protocol::dungeon::MorphRequest;

type Visitor = (
    &'static GameEntity,
    &'static mut Player,
    &'static Position,
    &'static Target,
    &'static mut ActiveStatusEffects,
    &'static mut GoalTracker,
);

/// The buff of a stone. `NPC_MUHAN_CHANGE_SOLO_75_A` gives `SKILL_MUHAN_A_75_BUFF01`. The stones
/// of a party are the letters C and D, as in the names of their texts.
fn buff_of(stone: u32) -> Option<&'static RefSkillData> {
    let code = &WorldData::characters().find_id(stone)?.common.id;
    let mut parts = code.strip_prefix("NPC_MUHAN_CHANGE_")?.split('_');
    let (group, level, letter) = (parts.next()?, parts.next()?, parts.next()?);
    let letter = match (group, letter) {
        ("SOLO", "A") => 'A',
        ("SOLO", "B") => 'B',
        ("PARTY", "A") => 'C',
        ("PARTY", "B") => 'D',
        _ => return None,
    };
    WorldData::skills().find_code(&format!("SKILL_MUHAN_{letter}_{level}_BUFF01"))
}

pub(super) fn requests(
    mut requests: MessageReader<PlayerInputEvent<MorphRequest>>,
    mut players: Query<Visitor, (With<Client>, Without<Dead>, Without<Recovery>)>,
    stones: Query<(&GameEntity, &Position), With<NPC>>,
    instances: Res<Instances>,
    time: Res<Time>,
    ids: Option<Res<ActionIdCounter>>,
    collector: Option<Res<SynchronizationCollector>>,
    mut commands: Commands,
) {
    let (Some(ids), Some(collector)) = (ids, collector) else { return requests.clear() };
    // The client has no reply to 759D, so a refusal stays silent.
    for request in requests.read() {
        let Ok((identity, mut player, here, target, mut status, mut goals)) = players.get_mut(request.player) else { continue };
        let Ok((stone, place)) = stones.get(target.entity()) else { continue };
        let running = instances.copies.get(&here.copy_number())
            .is_some_and(|copy| copy.fight.is_some() && copy.stage != Stage::Over);
        if !running || player.character.state != SpawningState::Finished || here.gap_to(place) >= MAX_TARGET_DISTANCE
            || disguise::essence_refused(&status) || status.is_action_blocked()
        {
            continue;
        }
        let Some(skill) = buff_of(stone.ref_id).filter(|skill| !player.timers.blocked(skill.group, time.elapsed())) else {
            continue;
        };
        player.timers.cast(skill.group, skill.timings.cooldown, skill.timings.next_delay, time.elapsed());
        goals.reset();
        disguise::take_form(
            (request.player, identity.unique_id), (skill, stone.ref_id), &mut status, &ids, &collector, &mut commands,
        );
    }
}

#[cfg(test)]
#[path = "morph_tests.rs"]
mod tests;
