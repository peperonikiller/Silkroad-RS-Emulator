//! The buffs of ranked guardians. A local leaderboard file can stand in for
//! the daily ranking, without any change to the Honor ledger.
use super::{ranking::Ranking, Academies};
use crate::{
    comp::{
        player::Player,
        status::{ActiveSkillBuff, ActiveStatusEffects},
        GameEntity, Health,
    },
    ext::ActionIdCounter,
    sync::{SynchronizationCollector, Update},
};
use bevy::prelude::*;
use silkroad_protocol::world::{SingleBuffRemoved, TimedItemBuffAdded};

pub(crate) const BRONZE: u32 = 20160;
const SILVER: u32 = 20161;
pub(crate) const GOLD: u32 = 20162;
pub(crate) const KING: u32 = 20163;
const SKILLS: [u32; 4] = [BRONZE, SILVER, GOLD, KING];


#[derive(Debug, PartialEq)]
struct Trial {
    guardian: u32,
    academy: u32,
    rank: usize,
}

fn parse(text: &str) -> Option<Trial> {
    let mut values = text.split_whitespace().map(str::parse::<u32>);
    let guardian = values.next()?.ok()?;
    let academy = values.next()?.ok()?;
    let score = values.next()?.ok()?;
    if guardian == 0 || academy == 0 || score <= 10 {
        return None;
    }
    let mut rank = 1;
    for other in values {
        // Ties in the fixture place the tested guardian last.
        if other.ok()? >= score {
            rank += 1;
        }
    }
    Some(Trial {
        guardian,
        academy,
        rank,
    })
}

fn skills(rank: usize) -> &'static [u32] {
    &SKILLS[..match rank {
        1..=5 => 4,
        6..=15 => 3,
        16..=30 => 2,
        31..=50 => 1,
        _ => 0,
    }]
}

pub(crate) fn active(status: &ActiveStatusEffects, id: u32) -> bool {
    status.buffs.iter().any(|b| b.skill_id == id && b.group_id == group(id))
}

fn group(id: u32) -> u32 {
    811 + (id - BRONZE)
}

pub(crate) fn damage(amount: u32, attacker: Option<&ActiveStatusEffects>, target: Option<&ActiveStatusEffects>) -> u32 {
    let out = if attacker.is_some_and(|s| active(s, GOLD)) {
        105
    } else {
        100
    };
    let incoming = if target.is_some_and(|s| active(s, GOLD)) {
        95
    } else {
        100
    };
    (u64::from(amount) * out * incoming / 10000).min(u64::from(u32::MAX)) as u32
}

/// The buff lasts until the next ranking has been read. Then it starts again.
fn until_next_ranking(now: chrono::NaiveTime) -> u32 {
    use chrono::Timelike;
    (86_400 - now.num_seconds_from_midnight() + 120) * 1000
}

/// Read the ranking from configs/local-honor-test.txt.
#[derive(Resource)]
pub(super) struct Fixture(pub bool);

fn buff(id: u32, token: u32, remaining_ms: u32) -> ActiveSkillBuff {
    let mut mods = silkroad_game_base::CombatStatModifiers::default();
    if id == SILVER {
        mods.speed_pct = 20.0;
    }
    ActiveSkillBuff {
        skill_id: id,
        group_id: group(id),
        token,
        origin: Default::default(),
        buff_interference: 0,
        remaining_ms,
        longer_ms: 0,
        mods,
        imbue_min: 0,
        imbue_max: 0,
        imbue_states: Vec::new(),
        is_imbue: false,
        is_berserk: false,
        bonus_hp: 0,
        bonus_mp: 0,
        sight: None,
    }
}

pub(super) fn sync(
    time: Res<Time>,
    mut next: Local<std::time::Duration>,
    directory: Res<Academies>,
    fixture: Res<Fixture>,
    ranking: Res<Ranking>,
    config: Res<crate::config::GameConfig>,
    ids: Res<ActionIdCounter>,
    updates: Res<SynchronizationCollector>,
    mut guardians: Query<(
        Entity,
        &GameEntity,
        &Player,
        &Health,
        &mut ActiveStatusEffects,
    )>,
) {
    if time.elapsed() < *next {
        return;
    }
    *next = time.elapsed() + std::time::Duration::from_secs(1);
    let trial = fixture
        .0
        .then(|| std::fs::read_to_string("configs/local-honor-test.txt").ok().and_then(|v| parse(&v)))
        .flatten();
    let remaining = until_next_ranking(chrono::Local::now().time());
    for (entity, actor, player, hp, mut status) in &mut guardians {
        let character = player.character.id;
        let ready = !hp.is_dead() && player.character.state == silkroad_game_base::SpawningState::Finished;
        let academy = directory.led_by(character).ok().filter(|_| ready && config.systems.academy).map(|group| group.id);
        let rank = match (academy, fixture.0) {
            (None, _) => 0,
            (Some(academy), true) => {
                trial.as_ref().filter(|t| t.guardian == character && t.academy == academy).map_or(0, |t| t.rank)
            },
            (Some(_), false) => ranking.rank_of(character),
        };
        let desired = skills(rank);
        for id in SKILLS {
            let existing = status
                .buffs
                .iter()
                .position(|b| b.skill_id == id && b.group_id == group(id));
            match (existing, desired.contains(&id)) {
                (Some(i), false) => {
                    let token = status.buffs.remove(i).token;
                    updates.send_update(Update::update_all(entity, SingleBuffRemoved { count: 1, token }));
                    tracing::info!(rank, id, "Honor buff removed");
                },
                (None, true) => {
                    let effect = buff(id, ids.next(), remaining);
                    let packet = TimedItemBuffAdded {
                        entity: actor.unique_id,
                        skill_id: id,
                        token: effect.token,
                        timer_mode: 0,
                        remaining_ms: effect.remaining_ms,
                    };
                    status.buffs.push(effect);
                    updates.send_update(Update::update_all(entity, packet));
                    tracing::info!(rank, id, "Honor buff granted");
                },
                _ => {},
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn honor_boundaries_and_eligibility() {
        for (rank, count) in [
            (0, 0),
            (1, 4),
            (5, 4),
            (6, 3),
            (15, 3),
            (16, 2),
            (30, 2),
            (31, 1),
            (50, 1),
            (51, 0),
        ] {
            assert_eq!(skills(rank).len(), count);
            if rank > 0 {
                let text = format!("55 6 11 {} 8", "12 ".repeat(rank - 1));
                assert_eq!(parse(&text).unwrap().rank, rank);
            }
        }
        for invalid in ["", "55 6 10", "0 6 40", "55 0 40", "55 6 20 x"] {
            assert!(parse(invalid).is_none());
        }
    }

    #[test]
    fn honor_effects_and_removal() {
        let mut status = ActiveStatusEffects::default();
        for id in skills(1) {
            status.buffs.push(buff(*id, *id, 86_400_000));
        }
        assert_eq!(damage(1000, Some(&status), None), 1050);
        assert_eq!(damage(1000, None, Some(&status)), 950);
        assert_eq!(damage(1000, Some(&status), Some(&status)), 997);
        assert_eq!(damage(u32::MAX, Some(&status), None), u32::MAX);
        assert_eq!(status.aggregate_modifiers().speed_pct, 20.);
        assert!(active(&status, KING));
        assert_eq!(status.tick_buffs(86_400_000).len(), 4);
        assert_eq!(damage(1000, Some(&status), None), 1000);
        assert!(!active(&status, KING));
    }
    #[test]
    fn honor_stats_at_each_tier() {
        let points = crate::comp::player::StatPoints::new(silkroad_game_base::Stats::new_preallocated(40, 40), 0);
        for (rank, hit, speed, damage_out, damage_in, king) in [
            (51, 70., 0., 1000, 1000, false),
            (50, 77., 0., 1000, 1000, false),
            (30, 77., 20., 1000, 1000, false),
            (15, 77., 20., 1050, 950, false),
            (5, 77., 20., 1050, 950, true),
        ] {
            let mut status = ActiveStatusEffects::default();
            for id in skills(rank) {
                status.buffs.push(buff(*id, *id, 86_400_000));
            }
            let stats = crate::game::combat_stats::compute_player_combat_stats(60, &points, None, None, Some(&status));
            assert_eq!(stats.hit_rate, hit);
            assert_eq!(status.aggregate_modifiers().speed_pct, speed);
            assert_eq!(damage(1000, Some(&status), None), damage_out);
            assert_eq!(damage(1000, None, Some(&status)), damage_in);
            assert_eq!(active(&status, KING), king);
        }
    }
}
