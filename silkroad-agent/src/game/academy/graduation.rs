//! Apply an award only after the transaction adding the graduation has committed.
use super::*;
use crate::comp::exp::Leveled;

pub(super) const GRADUATION_XP: u64 = 2_000_000;

#[derive(Message)]
pub(super) struct GraduationXp(pub u32);

pub(super) fn grant_xp(
    mut events: MessageReader<GraduationXp>,
    mut players: Query<(
        Entity,
        &crate::comp::player::Player,
        &crate::comp::GameEntity,
        &mut Leveled,
        &mut crate::comp::exp::Experienced,
        &mut crate::comp::exp::SP,
        &mut crate::game::quest::QuestJournal,
    )>,
    config: Res<crate::config::GameConfig>,
    mut levels: MessageWriter<crate::game::exp::LevelUpEvent>,
) {
    for GraduationXp(character) in events.read() {
        let Some((entity, _, actor, mut level, mut experience, mut sp, mut journal)) = players.iter_mut().find(|(_, p, ..)| p.character.id == *character) else {
            continue;
        };
        if journal.academy_xp_applied || level.current_level() >= config.max_level {
            continue;
        }
        let target = crate::comp::EntityReference(entity, *actor);
        crate::game::exp::apply_gain(
            &mut level,
            &mut experience,
            &mut sp,
            config.max_level,
            GRADUATION_XP,
            0,
            None,
            |level| {
                levels.write(crate::game::exp::LevelUpEvent { target, level });
            },
        );
        journal.academy_xp_applied = true;
    }
}
