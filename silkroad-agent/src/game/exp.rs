use crate::comp::damage::DamageReceiver;
use crate::comp::exp::{Experienced, Leveled, SP};
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::monster::{Monster, SpawnedBy};
use crate::comp::player::{Player, StatPoints};
use crate::comp::status::ActiveStatusEffects;
use crate::comp::pos::Position;
use crate::comp::{EntityReference, GameEntity, Health, Mana};
use crate::config::GameConfig;
use crate::event::EntityDeath;
use crate::game::boosters::{Boosters, Kind};
use crate::game::inventory::current_unix_ms;
use crate::game::combat_stats::{highest_mastery_level, vital_limits};
use crate::game::party::Parties;
use crate::world::{EntityLookup, WorldData};
use bevy::prelude::*;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_game_base::{calc_level_diff_bonus, calc_mastery_gap_multipliers, SpawningState};
use std::collections::HashMap;

const EXP_RECEIVE_RANGE_SQUARED: f32 = 1000.0 * 1000.0;

#[derive(Message)]
pub struct ReceiveExperienceEvent {
    pub source: Option<EntityReference>,
    pub target: EntityReference,
    pub exp: u64,
    pub sp: u64,
}

/// Computes authoritative RE-verified EXP and SP gain for a player from a monster kill:
/// - Base EXP from `CharacterData.txt` (`monster.exp`, fallback `level * 60`)
/// - Base SP-EXP derived from Silkroad 1:1 base pool scaled by Mastery Gap (`0x005B4860`)
/// - Level-difference scaling (`0x004938F0` / smooth decay for grey mobs)
/// - Damage contribution ratio & Party Auto-Share bonus (see `party_bonus`)
pub(crate) fn calculate_exp_and_sp(
    monster: &RefCharacterData,
    player_level: u8,
    highest_mastery: u8,
    rarity_mult: f32,
    contribution_ratio: f32,
    party_bonus_mult: f32,
    exp_rate: f32,
    sp_rate: f32,
) -> (u64, u64) {
    let base_exp = if monster.exp > 0 {
        monster.exp as f32
    } else {
        f32::from(monster.level.max(1)) * 60.0
    };
    let (gap_exp_mult, gap_sp_mult) = calc_mastery_gap_multipliers(player_level, highest_mastery);
    let level_diff_mult = calc_level_diff_bonus(i32::from(monster.level), i32::from(player_level)).clamp(0.10, 1.30);

    let shared_base = base_exp * rarity_mult * contribution_ratio.clamp(0.05, 1.0) * party_bonus_mult * level_diff_mult;
    let final_exp = (shared_base * gap_exp_mult * exp_rate).round().max(1.0) as u64;
    // Silkroad base SP-EXP scales alongside monster EXP (~1.0x base, boosted up to 1.9x at Gap 9)
    let final_sp = (shared_base * gap_sp_mult * sp_rate).round().max(1.0) as u64;
    (final_exp, final_sp)
}

// A sharing party owns one contribution, even if every member dealt damage.
// Pool damage before applying the existing 5% floor, mastery gap, and rounding.
fn damage_pools<K: Eq + std::hash::Hash>(
    distribution: &DamageReceiver,
    mut owner: impl FnMut(u32) -> Option<K>,
) -> HashMap<K, u64> {
    let mut pools = HashMap::new();
    for uid in distribution.all_attackers() {
        let damage = distribution.total_damage_of(uid);
        if damage > 0 {
            if let Some(entity) = owner(uid) {
                *pools.entry(entity).or_insert(0) += damage;
            }
        }
    }
    pools
}

/// What a party that shares experience gains on top. SRO_MSGTIP_116 to 119: 20 percent for each
/// further member, and 30, 60 or 90 percent for a monster 5, 7 or 9 levels above the member.
fn party_bonus(members: usize, monster: u8, member: u8) -> f32 {
    if members < 2 {
        return 1.0;
    }
    let strong = match monster.saturating_sub(member) {
        9.. => 90,
        7.. => 60,
        5.. => 30,
        _ => 0,
    };
    (100 + 20 * (members as u32 - 1) + strong) as f32 / 100.0
}

// Preserve the sum for equal modifiers and keep the existing one-point minimum.
// Resolve indivisible points in stable party order, independent of attacker order.
fn member_share(total: u64, count: u64, index: u64) -> u64 {
    (total / count + u64::from(index < total % count)).max(1)
}

pub(crate) fn distribute_experience(
    mut hunts:Query<&mut super::macro_settings::hunt::Run>,
    mut death_events: MessageReader<EntityDeath>,
    mut experience_writer: MessageWriter<ReceiveExperienceEvent>,
    // A defeated player and a destroyed transport are worth nothing.
    dead_query: Query<(&DamageReceiver, &Position, Option<&Monster>, Option<&SpawnedBy>), (Without<Player>, Without<super::companions::raid::Cart>, Without<super::companions::ambush::Raider>)>,
    lookup: Res<EntityLookup>,
    parties: Res<Parties>,
    receiver_query: Query<(
        &GameEntity,
        &Position,
        &Player,
        &Leveled,
        &Health,
        Option<&MasteryKnowledge>,
    )>,
    config: Res<GameConfig>,
    season: Option<Res<super::events::seasonal::Seasonal>>,
) {
    let boost = season.as_ref().map_or(1.0, |s| s.multiplier());
    let characters = WorldData::characters();
    for event in death_events.read() {
        let Ok((damage_distribution, death_location, monster_opt, origin)) = dead_query.get(event.died.0) else {
            continue;
        };
        if !SpawnedBy::pays(origin) {
            continue;
        }

        let Some(monster_data) = characters.find_id(event.died.1.ref_id) else {
            continue;
        };
        let rarity_mult: f32 = monster_opt.map_or(1.0, |m| {
            let base = match m.rarity.kind() {
                EntityRarityType::Champion => 2.0,
                EntityRarityType::Giant => 10.0,
                EntityRarityType::Elite => 3.0,
                EntityRarityType::Unique | EntityRarityType::Unique2 => 20.0,
                _ => 1.0,
            };
            if m.rarity.is_party() { base * 3.0 } else { base }
        });

        if monster_opt.is_some() {
            if let Some(killer)=event.killer {
                if let Ok(mut run)=hunts.get_mut(killer.0){run.kill()}
            }
        }
        let total_damage = damage_distribution.total_damage().max(1) as f32;
        let pools = damage_pools(damage_distribution, |uid| {
            let attacker = lookup.get_entity_for_id(uid)?;
            let (_, origin, player, _, _, _) = receiver_query.get(attacker).ok()?;
            if player.character.state != SpawningState::Finished
                || death_location.distance_to(origin) > EXP_RECEIVE_RANGE_SQUARED
            {
                return None;
            }
            // Pool only hits with the same recipients. Two distant attackers can
            // share a roster without being eligible for each other's damage.
            let members = parties.exp_pool(attacker).unwrap_or_else(|| vec![attacker]);
            let eligible: Vec<_> = members.iter().copied().filter(|&entity| {
                receiver_query.get(entity).is_ok_and(|(_, pos, peer, _, hp, _)| {
                    peer.character.state == SpawningState::Finished && !hp.is_dead()
                        && super::party::in_range(origin, pos)
                })
            }).collect();
            // A union shares the experience, but the bonus counts the attacker's own party only.
            let party = parties.exp_share_members(attacker);
            let own = eligible.iter().filter(|entity| party.map_or(**entity == attacker, |own| own.contains(entity))).count();
            (!eligible.is_empty()).then_some((eligible, own))
        });
        for ((eligible, own), damage) in pools {
            let count = eligible.len() as u64;
            for (index, entity) in eligible.into_iter().enumerate() {
                let (object, _, _, level, _, masteries) = receiver_query.get(entity).unwrap();
                let (object, level, mastery) = (*object, level.current_level(), highest_mastery_level(masteries));
                // Compute each member's effective pool at their own level/mastery.
                let (exp, sp) = calculate_exp_and_sp(
                    monster_data,
                    level,
                    mastery,
                    rarity_mult,
                    damage as f32 / total_damage,
                    party_bonus(own, monster_data.level, level),
                    config.drop.experience * boost,
                    config.drop.sp_experience * boost,
                );
                experience_writer.write(ReceiveExperienceEvent {
                    source: Some(event.died),
                    target: EntityReference(entity, object),
                    exp: member_share(exp, count, index as u64),
                    sp: member_share(sp, count, index as u64),
                });
            }
        }
    }
}

#[derive(Message)]
pub(crate) struct LevelUpEvent {
    pub target: EntityReference,
    pub level: u8,
}

/// Whole SP earned by each hunter this frame, including carried skill XP.
/// Keep these separate from changes to the spendable balance (donations, GM, quests).
#[derive(Resource, Default)]
pub(crate) struct HuntingSp(pub(crate) HashMap<Entity, u32>);

pub(crate) fn receive_experience(
    mut experience_events: MessageReader<ReceiveExperienceEvent>,
    mut level_up_events: MessageWriter<LevelUpEvent>,
    mut query: Query<(&mut Leveled, &mut Experienced, &mut SP, Option<&Boosters>)>,
    config: Res<GameConfig>,
    mut training: Option<ResMut<crate::game::academy::training::Training>>,
    mut hunting: Option<ResMut<HuntingSp>>,
) {
    let now = current_unix_ms();
    for event in experience_events.read() {
        let Ok((mut level, mut experienced, mut sp, boosters)) = query.get_mut(event.target.0) else {
            continue;
        };
        // Scrolls raise what a kill gives, not what a command gives. Quests do not come here.
        let raise = |kind, points| match boosters {
            Some(boosters) if event.source.is_some() => boosters.raise(kind, points, now),
            _ => points,
        };

        let exp = raise(Kind::Experience, event.exp);
        // The buff of an academy counts monsters. At the highest level it is kept.
        let shared = match &mut training {
            Some(training) if event.source.is_some() && level.current_level() < config.max_level => {
                training.hunted(event.target.0, event.exp)
            },
            _ => 0,
        };

        let before = sp.current();
        apply_gain(
            &mut level,
            &mut experienced,
            &mut sp,
            config.max_level,
            exp.saturating_add(shared),
            raise(Kind::SkillExperience, event.sp),
            event.source,
            |level| {
                level_up_events.write(LevelUpEvent {
                    target: event.target,
                    level,
                });
            },
        );
        if event.source.is_some() && config.systems.guild_extras && sp.current() > before {
            if let Some(gains) = hunting.as_deref_mut() {
                *gains.0.entry(event.target.0).or_default() += sp.current() - before;
            }
        }
    }
}

pub(crate) fn apply_gain(
    level: &mut Leveled,
    experienced: &mut Experienced,
    sp: &mut SP,
    cap: u8,
    exp: u64,
    sp_exp: u64,
    source: Option<EntityReference>,
    mut on_level: impl FnMut(u8),
) {
    let exp = if level.current_level() < cap { exp } else { 0 };
    if exp == 0 && sp_exp == 0 {
        return;
    }
    experienced.receive(exp, sp_exp, source);
    let received_sp = experienced.convert_sp();
    if received_sp > 0 {
        sp.gain(received_sp);
    }
    while level.current_level() < cap {
        let Some(required) = WorldData::levels().get_exp_for_level(level.current_level()) else {
            break;
        };
        if !experienced.try_level_up(required) {
            break;
        }
        level.level_up();
        on_level(level.current_level());
    }
}

pub(crate) fn reset_health_mana_on_level(
    mut level_up_events: MessageReader<LevelUpEvent>,
    mut query: Query<(&mut StatPoints, &mut Health, &mut Mana, Option<&ActiveStatusEffects>, Option<&mut Player>)>,
) {
    for event in level_up_events.read() {
        let Ok((mut stats, mut health, mut mana, status, player)) = query.get_mut(event.target.0) else {
            continue;
        };
        if let Some(mut player) = player {
            let character = &mut player.character;
            character.beginner_mark = Player::beginner_mark(character.beginner_mark, event.level, character.max_level);
        }
        stats.apply_level_up();
        let blue = status.map(|s| s.equipment).unwrap_or_default();
        let (h, m) = vital_limits(event.level, &stats, blue, status);
        if health.is_dead() {
            health.increase_max(h);
            mana.increase_max(m);
            continue;
        }
        health.upgrade(h);
        mana.upgrade(m);
    }
}

pub(crate) fn update_max_hp_mp_on_stat_change(
    mut query: Query<(&StatPoints, &Leveled, &mut Health, &mut Mana, Option<&ActiveStatusEffects>), Changed<StatPoints>>,
) {
    for (stats, leveled, mut health, mut mana, status) in query.iter_mut() {
        if stats.has_spent_points() {
            let blue = status.map(|s| s.equipment).unwrap_or_default();
            let (h, m) = vital_limits(leveled.current_level(), stats, blue, status);
            health.increase_max(h);
            mana.increase_max(m);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use silkroad_data::common::{RefCommon, RefOrigin};
    use silkroad_definitions::TypeId;

    #[test]
    fn beginner_mark_respects_saved_preference_and_highest_level() {
        assert!(Player::beginner_mark(true, 1, 1));
        assert!(Player::beginner_mark(true, 20, 20));
        assert!(!Player::beginner_mark(false, 19, 19));
        assert!(!Player::beginner_mark(true, 21, 20));
        assert!(!Player::beginner_mark(true, 20, 21));
        assert!(!Player::beginner_mark(true, 72, 72));
    }

    #[test]
    fn living_level_up_refills_both_bars_and_publishes_the_actual_gain() {
        let mut app = App::new();
        app.add_message::<LevelUpEvent>().add_systems(Update, reset_health_mana_on_level);
        let stats = StatPoints::new(Player::for_test("hero").character.stats, 0);
        let id = app.world_mut().spawn((stats, Health::new(7), Mana::with_max(9))).id();
        let target = EntityReference(id, GameEntity { unique_id: 1, ref_id: 1 });
        for level in [2, 3] {
            app.world_mut().write_message(LevelUpEvent { target, level });
        }
        app.update();
        let h = app.world().get::<Health>(id).unwrap();
        let m = app.world().get::<Mana>(id).unwrap();
        assert!(h.max_health > 7 && m.max_mana > 9);
        assert_eq!((h.current_health, m.current_mana), (h.max_health, m.max_mana));
        assert_eq!(h.change, Some(h.max_health as i32 - 7));
        assert_eq!(m.change, Some(m.max_mana as i32 - 9));
    }

    #[test]
    fn beginner_mark_expires_on_live_level_up_even_when_dead() {
        let mut app = App::new();
        app.add_message::<LevelUpEvent>().add_systems(Update, reset_health_mana_on_level);
        let mut player = Player::for_test("beginner");
        player.character.beginner_mark = true;
        player.character.max_level = 19;
        let stats = StatPoints::new(player.character.stats, 0);
        let id = app.world_mut().spawn((player, stats, Health::new(0), Mana::with_max(100))).id();
        let target = EntityReference(id, GameEntity { unique_id: 1, ref_id: 1 });
        for (level, expected) in [(20, true), (21, false), (22, false)] {
            app.world_mut().write_message(LevelUpEvent { target, level });
            app.update();
            assert_eq!(app.world().get::<Player>(id).unwrap().character.beginner_mark, expected);
            assert!(app.world().get::<Health>(id).unwrap().is_dead());
        }
    }

    pub(crate) fn test_mob(level: u8, exp: u32) -> RefCharacterData {
        RefCharacterData {
            common: RefCommon {
                service: true,
                ref_id: 1933,
                id: "MOB_CH_MANGNYANG".to_string(),
                type_id: TypeId(1, 2, 1, 1),
                country: RefOrigin::Chinese,
                despawn_time: Default::default(),
            },
            level,
            hp: 100,
            phy_def: 10.0,
            mag_def: 10.0,
            hit_rate: 15.0,
            parry_rate: 15.0,
            exp,
            rarity: EntityRarityType::Normal.into(),
            walk_speed: 15,
            run_speed: 45,
            berserk_speed: 90,
            base_range: 10,
            pickup_range: None,
            aggressive: false,
            skills: vec![],
        }
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to the 1.696 Media.pk2"]
    fn party_kill_rewards_follow_the_contributor_at_the_range_boundary() {
        use silkroad_game_base::{Heading, LocalPosition};
        let media = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841",
        ).unwrap();
        WorldData::load_data_from(&media).unwrap();
        let data = WorldData::characters();
        let mob = data.iter().find(|m| m.level == 20 && m.exp >= 100 && m.common.type_id.1 == 2).unwrap();
        let at = |x| Position::new(
            LocalPosition(25255u16.into(), cgmath::Vector3::new(x, 0., 200.)).to_global(), Heading(0.)
        );
        for (settings, x, shares) in [(4, 101., false), (6, 101., false), (5, 850., true), (7, 851., false)] {
            let mut app = App::new();
            app.init_resource::<GameConfig>()
                .init_resource::<EntityLookup>()
                .add_message::<EntityDeath>()
                .add_message::<ReceiveExperienceEvent>()
                .add_systems(Update, distribute_experience);
            let world = app.world_mut();
            let [attacker, peer] = [(1, 100.), (2, x)].map(|(uid, pos)| {
                let id = GameEntity { unique_id: uid, ref_id: 1 };
                world.spawn((id, Player::for_test("member"), at(pos), Leveled::new(20, 110), Health::new(100))).id()
            });
            world.resource_mut::<EntityLookup>().add_entity(1, attacker);
            world.insert_resource(Parties::for_test(&[attacker, peer], settings));
            let mut hits = DamageReceiver::default();
            hits.record_damage(1, 100);
            let dead = world.spawn((hits, at(120.))).id();
            let id = GameEntity { unique_id: 3, ref_id: mob.common.ref_id };
            world.write_message(EntityDeath { died: EntityReference(dead, id), killer: None });
            app.update();
            let rewards = app.world_mut().resource_mut::<Messages<ReceiveExperienceEvent>>()
                .drain().map(|e| (e.target.0, e.exp, e.sp)).collect::<Vec<_>>();
            assert_eq!(rewards.len(), if shares { 2 } else { 1 });
            assert_eq!(rewards[0].0, attacker);
            assert!(rewards[0].1 > 0 && rewards[0].2 > 0);
            if shares {
                assert_eq!(rewards[1].0, peer);
                assert!(rewards[0].1.abs_diff(rewards[1].1) <= 1);
                assert!(rewards[0].2.abs_diff(rewards[1].2) <= 1);
            }
            // The server buff applies equally to a solo attacker and a
            // party member who dealt no damage and handed in no flakes.
            crate::game::events::seasonal::simulate_boost(app.world_mut());
            app.world_mut().write_message(EntityDeath { died: EntityReference(dead, id), killer: None });
            app.update();
            let bonus = app.world_mut().resource_mut::<Messages<ReceiveExperienceEvent>>()
                .drain().map(|e| (e.target.0, e.exp, e.sp)).collect::<Vec<_>>();
            assert_eq!(bonus.len(), rewards.len());
            for ((player, exp, sp), (recipient, xp, skill)) in rewards.into_iter().zip(bonus) {
                assert_eq!(player, recipient);
                // Rate is applied before whole-number rounding and party splitting.
                assert!(xp.abs_diff(exp * 12 / 10) <= 2);
                assert!(skill.abs_diff(sp * 12 / 10) <= 2);
            }
            // What the bell of a quest woke teaches nothing.
            app.world_mut().entity_mut(dead).insert(crate::comp::monster::SpawnedBy::Quest(1));
            app.world_mut().write_message(EntityDeath { died: EntityReference(dead, id), killer: None });
            app.update();
            assert_eq!(app.world_mut().resource_mut::<Messages<ReceiveExperienceEvent>>().drain().count(), 0);
        }
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to the 1.696 Media.pk2"]
    fn a_union_shares_the_experience_but_the_bonus_counts_the_own_party() {
        use silkroad_game_base::{Heading, LocalPosition};
        let media = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841",
        ).unwrap();
        WorldData::load_data_from(&media).unwrap();
        let mob = WorldData::characters().iter().find(|m| m.level == 20 && m.exp >= 100 && m.common.type_id.1 == 2).unwrap();
        // Three hunt in the first party and two in the second. Everybody is near.
        let gained = |attackers: &[usize], joined: bool| {
            let mut app = App::new();
            let mut config = GameConfig::default();
            (config.drop.experience, config.drop.sp_experience) = (1.0, 1.0);
            app.insert_resource(config)
                .init_resource::<EntityLookup>()
                .add_message::<EntityDeath>()
                .add_message::<ReceiveExperienceEvent>()
                .add_systems(Update, distribute_experience);
            let world = app.world_mut();
            let at = Position::new(
                LocalPosition(25255u16.into(), cgmath::Vector3::new(100., 0., 200.)).to_global(), Heading(0.)
            );
            let players = [1, 2, 3, 4, 5].map(|uid| {
                let id = GameEntity { unique_id: uid, ref_id: 1 };
                let player = (id, Player::for_test("member"), at.clone(), Leveled::new(20, 110), Health::new(100));
                let player = world.spawn(player).id();
                world.resource_mut::<EntityLookup>().add_entity(uid, player);
                player
            });
            world.insert_resource(Parties::for_test_union(&[&players[..3], &players[3..]], 5, joined));
            let mut hits = DamageReceiver::default();
            for &attacker in attackers {
                hits.record_damage(attacker as u32 + 1, 100);
            }
            let dead = world.spawn((hits, at)).id();
            let id = GameEntity { unique_id: 9, ref_id: mob.common.ref_id };
            world.write_message(EntityDeath { died: EntityReference(dead, id), killer: None });
            app.update();
            let mut sums = [0; 5];
            for event in app.world_mut().resource_mut::<Messages<ReceiveExperienceEvent>>().drain() {
                sums[players.iter().position(|player| *player == event.target.0).unwrap()] += event.sp;
            }
            sums
        };
        // Skill experience, because players without a mastery gain hardly any other.
        let single = calculate_exp_and_sp(mob, 20, highest_mastery_level(None), 1.0, 1.0, 1.0, 1.0, 1.0).1;
        let close = |sum: u64, percent: u64| {
            let expected = single * percent / 100;
            assert!(sum.abs_diff(expected) <= 6, "{sum} instead of {expected}");
        };
        let all = |gained: [u64; 5]| {
            assert!(gained.iter().max().unwrap() - gained.iter().min().unwrap() <= 2, "{gained:?}");
            gained.iter().sum::<u64>()
        };
        // Two further members give 40 percent and one gives 20, never 80 for all five.
        close(all(gained(&[0], true)), 140);
        close(all(gained(&[3], true)), 120);
        // Each half of the damage has the bonus of the party that dealt it.
        close(all(gained(&[0, 3], true)), 130);
        // Two parties without a union share nothing.
        let alone = gained(&[0], false);
        close(alone.iter().sum(), 140);
        assert_eq!(alone[3..], [0, 0]);
    }

    #[test]
    fn auto_share_pools_all_eight_attackers_before_floor_and_rounding() {
        let mob = test_mob(20, 1001);
        let mut distribution = DamageReceiver::default();
        for uid in 1..=8 {
            distribution.record_damage(uid, 125);
        }
        let pools = damage_pools(&distribution, |_| Some(Entity::PLACEHOLDER));
        assert_eq!(pools.len(), 1);
        let ratio = pools[&Entity::PLACEHOLDER] as f32 / distribution.total_damage() as f32;
        let (exp, sp) = calculate_exp_and_sp(&mob, 20, 20, 1.0, ratio, party_bonus(8, 20, 20), 1.0, 1.0);
        for pool in [exp, sp] {
            assert_eq!(pool, 2402);
            assert_eq!((0..8).map(|index| member_share(pool, 8, index)).sum::<u64>(), pool);
        }
        assert_eq!(member_share(1, 8, 7), 1);
    }

    #[test]
    fn a_sharing_party_gains_what_the_tips_of_the_client_say() {
        let percent = |members, monster| (party_bonus(members, monster, 40) * 100.0).round() as u32;
        assert_eq!([1, 2, 3, 4, 8].map(|members| percent(members, 40)), [100, 120, 140, 160, 240]);
        assert_eq!([30, 44, 45, 46, 47, 48, 49, 60].map(|monster| percent(2, monster)), [120, 120, 150, 150, 180, 180, 210, 210]);
        assert_eq!(percent(1, 60), 100, "a single player has no party");
    }

    #[test]
    fn independent_damage_keeps_its_own_minimum_and_zero_damage_does_not_earn_exp() {
        let mut world = World::new();
        let party = world.spawn_empty().id();
        let solo = world.spawn_empty().id();
        let mut distribution = DamageReceiver::default();
        for (uid, amount) in [(1, 20), (2, 975), (3, 5), (4, 0)] {
            distribution.record_damage(uid, amount);
        }
        let pools = damage_pools(&distribution, |uid| Some(match uid {
            1 | 2 => party,
            3 => solo,
            _ => Entity::PLACEHOLDER,
        }));
        assert_eq!(pools, HashMap::from([(party, 995), (solo, 5)]));
        let ratio = pools[&solo] as f32 / distribution.total_damage() as f32;
        assert_eq!(
            calculate_exp_and_sp(&test_mob(20, 1000), 20, 20, 1.0, ratio, 1.0, 1.0, 1.0),
            (50, 50)
        );
    }

    #[test]
    fn mastery_gap_9_shifts_monster_exp_into_sp() {
        let mob = test_mob(20, 1000);
        let (exp_gap0, sp_gap0) = calculate_exp_and_sp(&mob, 20, 20, 1.0, 1.0, 1.0, 1.0, 1.0);
        let (exp_gap9, sp_gap9) = calculate_exp_and_sp(&mob, 20, 11, 1.0, 1.0, 1.0, 1.0, 1.0);

        assert_eq!(exp_gap0, 1000);
        assert_eq!(sp_gap0, 1000);
        assert_eq!(exp_gap9, 100);
        assert_eq!(sp_gap9, 1900);
    }
}
