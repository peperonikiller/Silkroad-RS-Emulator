//! Kills in a war (385F 11) and the battle ranks they bring (385F 0E).
use super::war::{Visitor, Wars};
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{GameEntity, Health};
use crate::event::EntityDeath;
use crate::ext::ActionIdCounter;
use crate::game::contest::{ContestKind, Contests};
use crate::game::status::build_skill_buff;
use crate::game::{action::apply_buff, toggles::next_token};
use crate::sync::SynchronizationCollector;
use bevy::prelude::*;
use silkroad_data::skilldata::RefSkillData;
use silkroad_protocol::fortress::{FortressNews, RankHolder};

/// siegefortressbattlerank.txt. One kill is one point (help row 49).
const POINTS: [u32; 6] = [45, 75, 135, 210, 300, 450];
/// The skill of the first rank there. The others follow it.
const FIRST_SKILL: u32 = 20510;

/// What one character did in the war that runs. A restart forgets it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Score {
    kills: u32,
    deaths: u32,
    /// The rank whose buff was given.
    rewarded: u8,
}

impl Score {
    pub(super) fn news(self) -> FortressNews {
        FortressNews::Kills { unknown: 0, kills: self.kills, deaths: self.deaths }
    }

    #[cfg(test)]
    pub(super) fn for_test(kills: u32) -> Self {
        Self { kills, ..default() }
    }
}

/// 0 for none, up to 6.
fn rank(kills: u32) -> u8 {
    POINTS.iter().filter(|points| kills >= **points).count() as u8
}

/// The buffs of the ranks.
pub(crate) fn is_rank(skill: u32) -> bool {
    (FIRST_SKILL..FIRST_SKILL + POINTS.len() as u32).contains(&skill)
}

type Fighter = (
    Entity,
    &'static Client,
    &'static Player,
    &'static GameEntity,
    &'static Contests,
    &'static Health,
    Option<&'static mut ActiveStatusEffects>,
    Option<&'static Visitor>,
);

pub(super) fn score(
    mut deaths: MessageReader<EntityDeath>,
    mut wars: ResMut<Wars>,
    mut fighters: Query<Fighter>,
    ids: Res<ActionIdCounter>,
    collector: Res<SynchronizationCollector>,
) {
    for death in deaths.read() {
        let Some(killer) = death.killer.as_ref().map(|killer| killer.0) else { continue };
        let Ok([winner, loser]) = fighters.get_many([killer, death.died.0]) else { continue };
        // The sides exist only inside a fortress whose war runs.
        let fortress = winner.7.map(|visitor| visitor.fortress).filter(|fortress| wars.rages(*fortress));
        let Some(fortress) = fortress.filter(|_| winner.4.opposes_in(ContestKind::Fortress, loser.4)) else { continue };
        let fallen = wars.scores.entry(loser.2.character.id).or_default();
        fallen.deaths += 1;
        loser.1.send(fallen.news());
        let points = wars.scores.entry(winner.2.character.id).or_default();
        let before = rank(points.kills);
        points.kills += 1;
        winner.1.send(points.news());
        let reached = rank(points.kills);
        if reached > before {
            for (entity, client, .., visitor) in &fighters {
                if visitor.is_some_and(|visitor| visitor.fortress == fortress) {
                    let name = winner.2.character.name.clone();
                    let who = if entity == killer { RankHolder::Own } else { RankHolder::Other { name } };
                    client.send(FortressNews::Rank { who, rank: reached });
                }
            }
        }
    }
    // Death ends every buff, so somebody who fell gets it after getting up.
    for (entity, _, player, model, _, health, status, visitor) in &mut fighters {
        let Some(score) = wars.scores.get(&player.character.id).copied() else { continue };
        let reached = rank(score.kills);
        if reached <= score.rewarded || health.is_dead() || !visitor.is_some_and(|visitor| wars.rages(visitor.fortress)) {
            continue;
        }
        let Some(mut status) = status else { continue };
        wars.scores.entry(player.character.id).or_default().rewarded = reached;
        let Some(skill) = skill(reached) else {
            tracing::error!(rank = reached, "The files do not know the skill of this battle rank");
            continue;
        };
        let mut buff = build_skill_buff(skill, next_token(&ids), health.max_health, 0);
        buff.origin.skill = Some(skill);
        apply_buff(entity, model.unique_id, &mut status, buff, &collector);
    }
}

#[cfg(not(test))]
fn skill(rank: u8) -> Option<&'static RefSkillData> {
    crate::world::WorldData::skills().find_id(FIRST_SKILL + u32::from(rank) - 1)
}

/// Most tests have no game data.
#[cfg(test)]
fn skill(rank: u8) -> Option<&'static RefSkillData> {
    use crate::game::status::tests::dummy_skill;
    use silkroad_data::skilldata::SkillType;
    let mut skill = dummy_skill(SkillType::Passive, Vec::new());
    (skill.ref_id, skill.group) = (FIRST_SKILL + u32::from(rank) - 1, 819 + u32::from(rank));
    Some(Box::leak(Box::new(skill)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_data::skilldata::SkillParam;

    #[test]
    fn ranks_of_the_client() {
        for (index, points) in POINTS.into_iter().enumerate() {
            assert_eq!((rank(points - 1), rank(points)), (index as u8, index as u8 + 1));
        }
        assert_eq!(rank(9_999), 6);
    }

    /// Help row 49 names these effects.
    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
    fn the_shipped_ranks_do_what_the_help_says() {
        use crate::world::WorldData;
        let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
        WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap()).unwrap();
        let buff = |rank| {
            let skill = WorldData::skills().find_id(FIRST_SKILL + rank - 1).unwrap();
            (skill, build_skill_buff(skill, 1, 1_000, 1_000))
        };
        let minutes: Vec<_> = (1..=6).map(|rank| buff(rank).1.remaining_ms / 60_000).collect();
        assert_eq!(minutes, [10, 10, 10, 10, 10, 30]);
        assert_eq!(buff(1).1.mods.hit_rate_flat, 5.);
        assert_eq!((buff(2).1.mods.hit_rate_flat, buff(2).1.mods.parry_rate_flat), (5., 5.));
        assert!(buff(3).0.params.iter().any(|param| matches!(param, SkillParam::Extension { tag, .. } if tag == "irgc")));
        assert_eq!((buff(4).1.mods.phy_atk_pct, buff(4).1.mods.mag_atk_pct, buff(4).1.bonus_hp), (10., 10., 0));
        assert_eq!((buff(5).1.mods.phy_atk_pct, buff(5).1.bonus_hp), (10., 100));
        let last = buff(6).1;
        assert_eq!((last.mods.phy_atk_pct, last.bonus_hp, last.mods.speed_pct), (10., 200, 20.));
        assert_eq!((last.mods.absorb_physical_pct, last.mods.absorb_magical_pct), (10., 10.));
    }
}
