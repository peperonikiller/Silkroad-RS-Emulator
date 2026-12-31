//! Player support casts. Resolve the target before paying the cost and again
//! at release, so death, party changes and movement during wind-up matter.
use super::*;
use crate::game::{
    disguise, hostility, training,
    cures::Cure,
    party::Parties,
    pulses::{Cycle, Pulses},
    links, toggles,
    revival::Restore,
};
use silkroad_data::skilldata::{RefSkillData, TargetOption as T};

pub(super) struct Cast {
    pub skill: &'static RefSkillData,
    pub target: u32,
    pub main: Entity,
    /// How far the caster reaches.
    pub reach: f32,
}
fn permitted(flags: &T, requires: bool, same: bool, grouped: bool) -> bool {
    if same {
        !requires || flags.contains(T::SELF)
    } else {
        flags.contains(T::ALLY) || grouped && flags.contains(T::PARTY)
    }
}
/// Radius and most members of a skill for the party.
pub(in crate::game) fn party_area(skill: &RefSkillData) -> Option<(u16, u8)> {
    area(skill).map(|(radius, limit, _)| (radius, limit))
}
fn area(skill: &RefSkillData) -> Option<(u16, u8, u32)> {
    skill.params.iter().find_map(|p| match *p {
        SkillParam::AOE {
            area_size,
            unknown_type,
            val1,
            val2,
            ..
        } if matches!(val2, 4 | 5) && area_size != 0 => Some((area_size, unknown_type.clamp(1, 8), val1.min(100))),
        _ => None,
    })
}
/// Restrict distribution to the current party. The lookup also excludes
/// disconnected members and blocked sight lines. Distances are squared.
pub(in crate::game) fn select_members(
    group: &[Entity],
    main: Entity,
    radius: u16,
    limit: u8,
    loss: u32,
    lowest: bool,
    mut lookup: impl FnMut(Entity) -> Option<(f32, u32, u32)>,
) -> Vec<(Entity, u32)> {
    let mut choices = Vec::new();
    for &e in group {
        let Some((distance, hp, max)) = lookup(e) else { continue };
        if hp == 0 || !distance.is_finite() || distance > f32::from(radius).powi(2) {
            continue;
        }
        let score = if lowest {
            hp as f32 / max.max(1) as f32
        } else if e == main {
            -1.
        } else {
            distance
        };
        choices.push((score, e));
    }
    choices.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    choices
        .into_iter()
        .take(limit.into())
        .enumerate()
        .map(|(i, (_, e))| (e, if i == 0 { 100 } else { 100 - loss }))
        .collect()
}

impl Cast {
    /// Only close a distance gap. A wall, a different floor or a non-party
    /// target must not turn a refused cast into a follow command.
    pub fn can_approach(&self, actor: Entity, positions: &Query<&mut Position>, parties: &Parties, nav: &Navmesh) -> bool {
        let (Ok(from), Ok(to)) = (positions.get(actor), positions.get(self.main)) else { return false };
        self.skill.requires_target && self.skill.range > 0
            && (self.timed() || links::of(self.skill).is_some())
            && parties.members(actor).is_some_and(|members| members.contains(&self.main))
            && from.distance_to(to) > self.reach.powi(2)
            && crate::game::party::in_range(from, to)
            && nav.clear_segment(from, to, |_| true)
    }

    fn timed(&self) -> bool {
        self.skill.params.iter().any(|v| matches!(v, SkillParam::Duration(ms) if *ms > 0))
    }

    pub fn resolve(
        &self,
        actor: Entity,
        actors: &Actors,
        positions: &Query<&mut Position>,
        parties: &Parties,
        nav: &Navmesh,
    ) -> Result<Vec<(Entity, u32)>, PerformActionError> {
        let invalid = PerformActionError::InvalidTarget;
        let group = parties.members(actor).unwrap_or(std::slice::from_ref(&actor));
        if !permitted(
            &self.skill.target,
            self.skill.requires_target,
            actor == self.main,
            group.contains(&self.main),
        ) {
            return Err(invalid);
        }
        let Ok((Some(_), id, _, _, Some(_), hp, ..)) = actors.get(self.main) else {
            return Err(invalid);
        };
        if hp.is_dead() || id.unique_id != self.target {
            return Err(invalid);
        }
        // It stays where its caster stands.
        if super::super::ground::lies(self.skill) {
            return Ok(vec![(actor, 100)]);
        }
        // It starts on its caster. The members in reach follow from there.
        if toggles::upkeep(self.skill).is_some() {
            let refusal = actors.get(actor).ok().and_then(|(_, _, _, _, _, _, _, status, ..)| toggles::refusal(self.skill, status));
            return refusal.map_or(Ok(vec![(actor, 100)]), Err);
        }
        let (Ok(from), Ok(center)) = (positions.get(actor), positions.get(self.main)) else {
            return Err(invalid);
        };
        let linked = links::of(self.skill).is_some();
        if linked {
            let status = |entity| actors.get(entity).ok().map(|(_, _, _, _, _, _, _, status, ..)| (entity, status));
            let (Some(caster), Some(target)) = (status(actor), status(self.main)) else { return Err(invalid) };
            let refusal = links::refusal(self.skill, group.contains(&self.main), caster, target);
            if let Some(error) = refusal { return Err(error); }
        }
        if actor != self.main
            && (from.distance_to(center) > self.reach.powi(2)
                || !nav.clear_segment(from, center, |_| true))
        {
            return Err(PerformActionError::InvalidDistance);
        }
        if linked {
            return Ok(vec![(self.main, 100)]);
        }
        let Some((radius, limit, loss)) = area(self.skill) else {
            return Ok(vec![(self.main, 100)]);
        };
        if !group.contains(&self.main) {
            return Err(invalid);
        }
        // It stays with its caster and looks for the weakest member at every step.
        if actor == self.main && super::super::pulses::seeks_weakest(self.skill).is_some() {
            return Ok(vec![(actor, 100)]);
        }
        let lowest = self
            .skill
            .params
            .iter()
            .any(|p| matches!(p,SkillParam::Extension{tag,..} if tag=="eshp"));
        let selected = select_members(group, self.main, radius, limit, loss, lowest, |e| {
            let pos = positions.get(e).ok()?;
            let (Some(_), _, _, _, Some(_), health, ..) = actors.get(e).ok()? else {
                return None;
            };
            if e != self.main && !nav.clear_segment(center, pos, |_| true) {
                return None;
            }
            Some((center.distance_to(pos), health.current_health, health.max_health))
        });
        if selected.is_empty() {
            return Err(invalid);
        }
        Ok(selected)
    }

    pub fn release(
        &self,
        actor: Entity,
        targets: &[(Entity, u32)],
        actors: &mut Actors,
        ids: &ActionIdCounter,
        collector: &SynchronizationCollector,
        pulses: &mut Pulses,
    ) {
        let skill = self.skill;
        let caster = actors.get(actor).map_or(0, |(_, id, ..)| id.unique_id);
        if toggles::upkeep(skill).is_some() {
            if let Ok((_, id, _, _, _, hp, mp, mut status, ..)) = actors.get_mut(actor) {
                let limits = (hp.max_health, mp.map_or(0, |mp| mp.max_mana));
                toggles::start(actor, id.unique_id, skill, &mut status, toggles::next_token(ids), limits, collector);
            }
            return;
        }
        if links::of(skill).is_some() {
            for &(target, _) in targets {
                let Ok(uid) = actors.get(target).map(|(_, id, ..)| id.unique_id) else { continue };
                links::start(skill, (actor, caster), (target, uid), ids, collector, |entity, change| {
                    if let Ok((_, _, _, _, _, _, _, mut status, ..)) = actors.get_mut(entity) {
                        change(&mut status);
                    }
                });
            }
            return;
        }
        // The target may be somebody else, so this must not look at its passives.
        let (cycle, healed, trained) = {
            let status = actors.get(actor).ok().map(|row| row.7);
            let healed = |hp, mp| hostility::heal_amount(skill, status, hp, mp);
            let base = skill.params.iter().find_map(|param| match *param {
                SkillParam::Heal { hp_abs, mp_abs, .. } => Some(healed(hp_abs, mp_abs)),
                _ => None,
            }).unwrap_or_default();
            (Cycle::new(skill, base), base, status.map(|status| status.attack_values.clone()).unwrap_or_default())
        };
        let cure = Cure::of_skill(skill);
        let timed = self.timed();
        for &(e, scale) in targets {
            let Ok((Some(_), entity, _, _, Some(_), mut hp, mut mp, mut status, ..)) = actors.get_mut(e) else {
                continue;
            };
            // A cure leaves no buff. The next status update shows what ended.
            let mut direct = cure.is_some();
            for state in cure.map(|cure| cure.ending(&status.bad_status)).into_iter().flatten() {
                status.bad_status.cure(state);
            }
            for p in &skill.params {
                match *p {
                    SkillParam::Heal {
                        hp_abs: _,
                        hp_percentage,
                        mp_abs: _,
                        mp_percentage,
                    } => {
                        direct = true;
                        if cycle.is_some() {
                            continue;
                        }
                        let points = |flat, pct, max| {
                            (u64::from(Restore::points(flat, pct, max)) * u64::from(scale) / 100) as u32
                        };
                        let h = points(healed.0, hp_percentage, hp.max_health);
                        if h > 0 {
                            hp.regenerate(toggles::heal_received(&status, h));
                        }
                        if let Some(m) = mp.as_mut() {
                            let gain = points(healed.1, mp_percentage, m.max_mana);
                            if gain > 0 {
                                m.regenerate(gain);
                            }
                        }
                    },
                    _ => {},
                }
            }
            if timed || !direct {
                let token = match ids.next() {
                    0 => ids.next(),
                    id => id,
                };
                let mut buff = build_skill_buff(skill, token, hp.max_health, mp.as_deref().map_or(0, |m| m.max_mana));
                stealth::improve(&mut buff, skill, &trained);
                training::improve(&mut buff, skill, &trained);
                if let Some(c) = &cycle {
                    pulses.heal(actor, e, scale, token, buff.remaining_ms, c);
                }
                buff.origin.caster = caster;
                // Later checks ask what the look is worth.
                buff.origin.skill = disguise::changes(skill).then_some(skill);
                apply_buff(e, entity.unique_id, &mut status, buff, collector);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn support_filters_members_at_release_and_prioritizes_the_injured() {
        let group = [1, 2, 3, 4, 5, 6].map(Entity::from_bits);
        let [caster, ally, injured, dead, far, blocked] = group;
        let lookup = |id| {
            if id == caster {
                Some((0., 80, 100))
            } else if id == ally {
                Some((100., 600, 1000))
            } else if id == injured {
                Some((250. * 250., 20, 100))
            } else if id == dead {
                Some((1., 0, 100))
            } else if id == far {
                Some((251. * 251., 5, 100))
            } else {
                assert_eq!(id, blocked);
                None
            }
        };
        assert_eq!(
            select_members(&group, caster, 250, 8, 0, false, lookup),
            [(caster, 100), (ally, 100), (injured, 100)]
        );
        assert_eq!(
            select_members(&group, caster, 250, 2, 30, true, lookup),
            [(injured, 100), (ally, 70)]
        );
        assert_eq!(
            select_members(&[caster, far], caster, 250, 8, 0, false, lookup),
            [(caster, 100)]
        );
    }

    /// The leader heals a party that is split over two copies of one map.
    #[test]
    fn heals_and_buffs_stay_in_their_copy() {
        use bevy::ecs::system::RunSystemOnce;
        use crate::comp::pos::Copied;
        use silkroad_game_base::{GlobalPosition, Heading};
        let place = |copy: u32, x: f32| {
            let place = Position::new(GlobalPosition(cgmath::Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.));
            match std::num::NonZeroU32::new(copy) {
                Some(copy) => place.inside(Copied::new(copy, place.position())),
                None => place,
            }
        };
        let mut world = World::new();
        let party = [(1, 0.), (1, 5.), (2, 5.), (0, 5.)].map(|(copy, x)| place(copy, x));
        let nav = Navmesh::flat_for_test(party[0].position().region());
        let mut uid = 0;
        let party = party.map(|place| {
            uid += 1;
            let client = Client(skrillax_server::Connection::detached().0);
            let object = GameEntity { unique_id: uid, ref_id: 1907 };
            world.spawn((client, object, place, Player::for_test("player"), Health::new(100), ActiveStatusEffects::default())).id()
        });
        let [healer, near, other, outside] = party;
        let parties = Parties::for_test(&party, 0);
        let skill = |params| {
            let mut skill = crate::game::status::tests::dummy_skill(silkroad_data::skilldata::SkillType::Action, params);
            (skill.requires_target, skill.range, skill.target) = (true, 200, T::SELF | T::PARTY | T::ALLY);
            &*Box::leak(Box::new(skill))
        };
        let area = SkillParam::AOE { origin: 1, area_type: 2, area_size: 250, unknown_type: 8, val1: 0, val2: 4 };
        let (single, group) = (skill(vec![]), skill(vec![area]));
        world
            .run_system_once(move |actors: Actors, positions: Query<&mut Position>| {
                let resolve = |skill, main, target| {
                    Cast { skill, target, main, reach: skill.range.into() }.resolve(healer, &actors, &positions, &parties, &nav).ok()
                };
                assert_eq!(resolve(group, healer, 1), Some(vec![(healer, 100), (near, 100)]));
                assert_eq!(resolve(single, near, 2), Some(vec![(near, 100)]));
                assert_eq!((resolve(single, other, 3), resolve(single, outside, 4)), (None, None));
            })
            .unwrap();
    }

    /// Casts `skill` at the first of these people, who all belong to one party.
    /// Returns the states and the number of buffs that each of them has then.
    fn after(skill: &'static RefSkillData, ill: &[&[(BadStatusType, u8)]]) -> Vec<(u32, usize)> {
        use bevy::ecs::system::RunSystemOnce;
        let place = Position::new(
            silkroad_game_base::GlobalPosition(cgmath::Vector3::new(10_000., 0., 10_000.)),
            silkroad_game_base::Heading(0.),
        );
        let nav = Navmesh::flat_for_test(place.position().region());
        let mut world = World::new();
        world.init_resource::<ActionIdCounter>();
        world.init_resource::<SynchronizationCollector>();
        world.init_resource::<Pulses>();
        let mut uid = 0;
        let people: Vec<_> = ill
            .iter()
            .map(|states| {
                uid += 1;
                let mut status = ActiveStatusEffects::default();
                for &(kind, level) in *states {
                    status.bad_status.apply(kind, 60_000, 0, level, 99);
                }
                let client = Client(skrillax_server::Connection::detached().0);
                let object = GameEntity { unique_id: uid, ref_id: 1907 };
                world.spawn((client, object, place.clone(), Player::for_test("player"), Health::new(100), status)).id()
            })
            .collect();
        let (parties, main) = (Parties::for_test(&people, 0), people[0]);
        world
            .run_system_once(
                move |mut actors: Actors,
                      positions: Query<&mut Position>,
                      ids: Res<ActionIdCounter>,
                      collector: Res<SynchronizationCollector>,
                      mut pulses: ResMut<Pulses>| {
                    let cast = Cast { skill, target: 1, main, reach: skill.range.into() };
                    let targets = cast.resolve(main, &actors, &positions, &parties, &nav).ok().unwrap();
                    cast.release(main, &targets, &mut actors, &ids, &collector, &mut pulses);
                },
            )
            .unwrap();
        people
            .iter()
            .map(|&person| {
                let status = world.get::<ActiveStatusEffects>(person).unwrap();
                (status.bad_status.bitmask_u32(), status.buffs.len())
            })
            .collect()
    }

    fn made(params: Vec<SkillParam>) -> &'static RefSkillData {
        let mut skill = crate::game::status::tests::dummy_skill(silkroad_data::skilldata::SkillType::Action, params);
        (skill.range, skill.target) = (200, T::SELF | T::PARTY | T::ALLY);
        Box::leak(Box::new(skill))
    }

    fn tag(tag: &str, values: &[u32]) -> SkillParam {
        SkillParam::Extension { tag: tag.into(), values: values.to_vec() }
    }

    use silkroad_game_base::BadStatusType;

    #[test]
    fn a_curing_skill_ends_states_and_leaves_no_buff() {
        use BadStatusType::*;
        let cure = || vec![tag("curt", &[63, 68]), tag("curl", &[25_145_280, 100, 3]), tag("rcur", &[2])];
        let single = made(cure());
        // All weak elements, and two of the three weak curses.
        let ill = [(Burn, 68), (Freezing, 20), (Poison, 69), (Bleed, 3), (Dull, 1), (Fear, 2), (Panic, 4), (Stun, 1)];
        let [(left, buffs)] = after(single, &[&ill])[..] else { panic!() };
        let kept = Poison.bit() | Panic.bit() | Stun.bit();
        assert_eq!((left & kept, (left & !kept).count_ones(), buffs), (kept, 1, 0));
        assert_eq!(left & (Burn.bit() | Freezing.bit()), 0);
        // A cast without anything to end leaves no icon either.
        assert_eq!(after(single, &[&[]]), [(0, 0)]);
        // Only the main target, or the whole party.
        assert_eq!(after(single, &[&[(Burn, 1)], &[(Burn, 1)]]), [(0, 0), (Burn.bit(), 0)]);
        let mut group = cure();
        group.push(SkillParam::AOE { origin: 1, area_type: 1, area_size: 200, unknown_type: 8, val1: 0, val2: 5 });
        assert_eq!(after(made(group), &[&[(Burn, 1)], &[(Bleed, 3), (Poison, 69)]]), [(0, 0), (Poison.bit(), 0)]);
    }

    #[test]
    fn fire_shield_is_a_buff_and_ends_nothing() {
        let shield = made(vec![
            SkillParam::Duration(335_294),
            SkillParam::ReduceNegativeEffects { kind: 63, amount: 18, empty: 0 },
        ]);
        let ill = [(BadStatusType::Burn, 1), (BadStatusType::Stun, 1)];
        let kept = BadStatusType::Burn.bit() | BadStatusType::Stun.bit();
        assert_eq!(after(shield, &[&ill]), [(kept, 1)]);
    }

    /// Every rank of a player's cure against states at and above its limits.
    #[test]
    #[ignore = "requires local Media.pk2"]
    fn packed_curing_skills_follow_their_records() {
        use BadStatusType::*;
        let mut families = std::collections::BTreeMap::new();
        for skill in crate::world::packed_test_skills().iter() {
            let value = |name: &str, index: usize| {
                skill.params.iter().find_map(|p| match p {
                    SkillParam::Extension { tag, values } if tag == name => Some(values[index]),
                    _ => None,
                })
            };
            if !skill.id.starts_with("SKILL_") || value("curl", 0).is_none() && value("curt", 0).is_none() {
                assert!(skill.id.starts_with("MSKILL_") || Cure::of_skill(skill).is_none(), "{}", skill.id);
                continue;
            }
            let family = skill.id.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
            *families.entry(family.to_string()).or_insert(0) += 1;
            let cure = Cure::of_skill(skill).unwrap();
            let level = value("curl", 2).unwrap() as u8;
            let ended = |list: &[(BadStatusType, u8)]| {
                let mut states = silkroad_game_base::BadStatusState::default();
                for &(kind, level) in list {
                    states.apply(kind, 60_000, 0, level, 1);
                }
                // The most of many casts, for the skills with a chance.
                (0..200).map(|_| cure.ending(&states).len()).max().unwrap()
            };
            let Some(points) = value("curt", 1) else {
                // Socket Stone of Liberation: stun, sleep, bind and dull.
                assert!(crate::game::cures::usable_while_blocked(skill) && permitted(&skill.target, skill.requires_target, true, false));
                assert_eq!(value("curl", 0), Some(Stun.bit() | Sleep.bit() | Bind.bit() | Dull.bit()), "{}", skill.id);
                assert_eq!((ended(&[(Stun, level)]), ended(&[(Stun, level + 1), (Bleed, 1), (Burn, 1)])), (1, 0));
                continue;
            };
            assert!(!crate::game::cures::usable_while_blocked(skill));
            let count = value("rcur", 0).unwrap() as usize;
            assert_eq!(ended(&[(Bleed, level), (Dull, level), (Fear, 1), (Panic, 1)]), count, "{}", skill.id);
            assert_eq!(ended(&[(Bleed, level + 1), (Stun, 1), (Petrify, 1)]), 0, "{}", skill.id);
            // A strength is stored up to 255.
            let points = points.min(255) as u8;
            assert_eq!(ended(&[(Burn, points), (Poison, points), (Freezing, 1), (Frostbite, 1)]), 4, "{}", skill.id);
            if let Some(stronger) = points.checked_add(1) {
                assert_eq!(ended(&[(Burn, stronger)]), 0, "{}", skill.id);
            }
        }
        println!("{families:?}");
        assert!(families.len() >= 20, "{families:?}");
    }

    #[test]
    #[ignore = "requires local Media.pk2"]
    fn packed_support_targets_and_effects() {
        let skills = crate::world::packed_test_skills();
        let speed = skills.find_id(9734).unwrap();
        assert_eq!(area(speed), Some((300, 8, 0)));
        let buff = build_skill_buff(speed, 17, 500, 500);
        assert_eq!((buff.mods.speed_pct, buff.remaining_ms), (20., 600000));
        let party_heal = skills.find_id(10139).unwrap();
        assert_eq!(area(party_heal), Some((250, 8, 0)));
        assert!(Cycle::new(party_heal, (0, 0)).is_none());
        let direct = skills.find_id(10047).unwrap();
        assert!(permitted(&direct.target, direct.requires_target, false, false));
        assert_eq!(area(direct), None);
        let regen = skills.find_id(10173).unwrap();
        assert!(Cycle::new(regen, (0, 0)).is_some());
        let mut status = ActiveStatusEffects::default();
        let original = build_skill_buff(regen, 53, 500, 500);
        assert_eq!(original.remaining_ms, 16000);
        status.add_or_replace_buff(original);
        assert_eq!(
            status.add_or_replace_buff(build_skill_buff(regen, 55, 500, 500)),
            vec![53]
        );
        assert_eq!(status.cancel_buff(55).unwrap().token, 55);
        assert!(status.buffs.is_empty());
        let res = skills.find_id(1574).unwrap();
        use crate::game::revival::{Cast, is_followup};
        assert!(Cast::new(res, 22, 30).unwrap().restore.followup.is_none());
        for (id, buff_id) in [(10267, 10272), (10273, 10275), (10274, 10276)] {
            let revive = skills.find_id(id).unwrap();
            let buff = skills.find_id(buff_id).unwrap();
            assert!(!is_followup(&revive.id) && is_followup(&buff.id));
            assert_eq!(Cast::new(revive, 22, 30).unwrap().restore.followup, Some(buff_id));
            assert_eq!(build_skill_buff(buff, 21, 500, 500).remaining_ms, 120_000);
        }
        assert!(permitted(&res.target, res.requires_target, false, false));
        assert!(!permitted(&res.target, res.requires_target, true, false));
    }
    #[test]
    fn self_ally_party_and_enemy_are_distinct() {
        assert!(permitted(&T::NONE, false, true, false));
        assert!(!permitted(&T::NONE, false, false, true));
        assert!(!permitted(&T::ALLY, true, true, true));
        assert!(permitted(&T::ALLY, true, false, false));
        assert!(!permitted(&T::PARTY, true, false, false));
        assert!(permitted(&T::PARTY, true, false, true));
        assert!(!permitted(&T::ENEMY_MONSTER, true, false, true));
    }
}
