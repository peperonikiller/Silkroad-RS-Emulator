//! Which skills a fellow pet has and when it uses them by itself. The client
//! data holds one row for every rank, and a rank needs a level of the pet.
use super::super::pet::Pet;
use super::super::store;
use super::super::world::{Active, Collector, Companions};
use super::super::Kind;
use super::{CANNOT_FIND_SKILL, FIRST_BOOK, OWN_SKILLS, SLOTS};
use crate::comp::status::ActiveStatusEffects;
use crate::ext::DbPool;
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use crate::world::WorldData;
use bevy::prelude::*;
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_game_base::BadStatusType;
use silkroad_protocol::fellow::{FellowSkillRemoval, FellowSkillRemoved, FellowSkillSwitch, FellowSkillSwitched};

/// The rank of the same skill for this level.
pub(super) fn rank(first: &RefSkillData, level: u8) -> Option<&'static RefSkillData> {
    use std::{collections::HashMap, sync::OnceLock};
    static RANKS: OnceLock<HashMap<u32, Vec<&'static RefSkillData>>> = OnceLock::new();
    let ranks = RANKS.get_or_init(|| {
        let mut ranks = HashMap::<_, Vec<_>>::new();
        for skill in WorldData::skills().iter().filter(|skill| skill.id.starts_with("P2SKILL_")) {
            ranks.entry(skill.group).or_default().push(skill);
        }
        ranks
    });
    let ranks = ranks.get(&first.group)?.iter().copied();
    ranks.filter(|skill| needed_level(skill) <= level).max_by_key(|skill| needed_level(skill))
}

fn needed_level(skill: &RefSkillData) -> u8 {
    skill.mastery_level.map_or(1, |level| level.get())
}

/// The place of a skill among the switches: its own six, then the books.
pub(super) fn all(pet: &Pet) -> impl Iterator<Item = (u8, &'static RefSkillData)> + '_ {
    let level = pet.level();
    let own = pet.model.skills.iter().take(usize::from(OWN_SKILLS)).enumerate()
        .filter_map(|(index, &skill)| Some((index as u8, WorldData::skills().find_id(skill)?)));
    let own = own.filter_map(move |(index, first)| Some((index, rank(first, level)?)));
    let books = (FIRST_BOOK..SLOTS).filter(move |&slot| place_open(slot, level));
    let books = books.filter_map(move |slot| {
        let code = pet.bag.get(slot)?.reference.linked_skill.as_deref()?;
        Some((OWN_SKILLS + slot - FIRST_BOOK, WorldData::skills().find_code(code)?))
    });
    own.chain(books.filter(move |(_, skill)| needed_level(skill) <= level))
}

/// 00E56D40 opens one more place for a book every 30 levels.
pub(super) fn place_open(slot: u8, level: u8) -> bool {
    slot <= level / 30 + 7
}

/// The skills of its amulet and choker have no switch.
fn specials(pet: &Pet) -> impl Iterator<Item = &'static RefSkillData> + '_ {
    super::gear::worn(pet)
        .filter_map(|item| item.reference.linked_skill.as_deref())
        .filter_map(|code| WorldData::skills().find_code(code))
        .flat_map(|skill| {
            // An amulet that stores skill points names the recall in column 121.
            let recall = skill.id.replace("_SP_SAVE_", "_SP_GET_");
            let recall = (recall != skill.id).then(|| WorldData::skills().find_code(&recall)).flatten();
            std::iter::once(skill).chain(recall)
        })
}

/// The part of the skill experience that its amulet keeps: `spsv 100 80` has
/// the percentage in the second number.
pub(super) fn kept_sp(pet: &Pet) -> Option<u8> {
    specials(pet).find_map(|skill| Some(condition(skill).filter(|rule| rule.attribute == "spsv")?.whom))
}

/// The skill of its choker, for the time when its master is berserk.
pub(super) fn frenzy(pet: &Pet) -> Option<&'static RefSkillData> {
    specials(pet).find(|skill| condition(skill).is_some_and(|rule| rule.attribute == "hwan"))
}

/// The skill behind a request. The client may name any rank of it.
pub(super) fn known(pet: &Pet, id: u32) -> Option<(Option<u8>, &'static RefSkillData)> {
    let group = WorldData::skills().find_id(id)?.group;
    // The special skills have one rank, and some share the group 0.
    let switched = all(pet).filter(|(_, skill)| skill.group == group).map(|(place, skill)| (Some(place), skill));
    let mut known = switched.chain(specials(pet).filter(|skill| skill.ref_id == id).map(|skill| (None, skill)));
    known.next()
}

pub(super) fn attacks(skill: &RefSkillData) -> bool {
    skill.params.iter().any(|param| matches!(param, SkillParam::Attack { .. }))
}

pub(super) struct Rule<'a> {
    pub attribute: &'a str,
    pub value: u32,
    pub whom: u8,
    pub chance: u8,
}

impl Rule<'_> {
    /// Whether the effect is for the pet itself.
    pub fn for_itself(&self) -> bool {
        matches!(self.attribute, "php" | "phpp" | "pbf" | "hwan")
    }
}

pub(super) fn condition(skill: &RefSkillData) -> Option<Rule<'_>> {
    skill.params.iter().find_map(|param| match param {
        SkillParam::PetBuff { attribute, value, whom, chance } => {
            Some(Rule { attribute, value: *value, whom: *whom, chance: *chance })
        },
        _ => None,
    })
}

/// What a condition can ask about. Health and mana are percentages.
#[derive(Clone, Copy)]
pub(super) struct Moment<'a> {
    pub pet_hp: u32,
    pub master_hp: u32,
    pub master_mp: u32,
    pub target_hp: Option<u32>,
    pub pet: &'a ActiveStatusEffects,
    pub master: &'a ActiveStatusEffects,
}

fn carries(status: &ActiveStatusEffects, skill: &RefSkillData) -> bool {
    status.buffs.iter().any(|buff| buff.group_id == skill.group)
}

/// Without the chance. The help texts of the skills explain most conditions.
pub(super) fn holds(skill: &RefSkillData, now: &Moment) -> bool {
    let Some(rule) = condition(skill) else { return attacks(skill) };
    match (rule.attribute, rule.whom) {
        ("all", _) => true,
        ("mhp" | "php", 2) => now.target_hp.is_some_and(|hp| hp <= rule.value),
        ("mhp" | "mhpp", _) => now.master_hp <= rule.value && !carries(now.master, skill),
        ("mmp", _) => now.master_mp <= rule.value,
        ("php" | "phpp", _) => now.pet_hp <= rule.value && !carries(now.pet, skill),
        ("mbf", _) => !carries(now.master, skill),
        ("pbf", _) => !carries(now.pet, skill),
        ("mdbf", _) => {
            let state = match &rule.value.to_be_bytes() {
                b"\0\0bl" => BadStatusType::Bleed,
                b"csmd" => BadStatusType::Weaken,
                b"cspd" => BadStatusType::Decay,
                _ => return false,
            };
            now.master.bad_status.has(state) && !carries(now.master, skill)
        },
        ("hwan", _) => now.master.is_berserk() && !carries(now.pet, skill),
        // `spsv` and `spgt` belong to the skill points, `mdie` to sockets.
        _ => false,
    }
}

/// 7421 and 7425.
pub(super) fn switches(
    mut requests: MessageReader<PlayerInputEvent<FellowSkillSwitch>>,
    mut removals: MessageReader<PlayerInputEvent<FellowSkillRemoval>>,
    mut owners: Query<Collector, Without<Recovery>>,
    companions: Res<Companions>,
    (mut writes, tasks, pool): (ResMut<ProgressionWrites>, Res<TaskCreator>, Res<DbPool>),
) {
    for event in requests.read() {
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        let FellowSkillSwitch { pet: uid, skill, on } = event.input;
        let shown = shown_fellow(&companions, event.player, uid);
        let keeper = owner.keeper.as_deref_mut().filter(|keeper| !keeper.locked);
        let pet = keeper.zip(shown).and_then(|(keeper, active)| keeper.get_mut(active.pet));
        let place = pet.as_deref().and_then(|pet| known(pet, skill)?.0);
        let Some((pet, place)) = pet.zip(place) else {
            owner.client.send(FellowSkillSwitched::Failure { reason: CANNOT_FIND_SKILL });
            continue;
        };
        if let Some(fellow) = pet.fellow.as_mut() {
            let bit = 1 << place;
            let next = if on { fellow.auto_skills | bit } else { fellow.auto_skills & !bit };
            if next != fellow.auto_skills {
                fellow.auto_skills = next;
                store::save(&mut writes, &tasks, &pool, owner.player, pet);
            }
        }
        owner.client.send(FellowSkillSwitched::Success { pet: uid, skill, on });
    }
    // No item of the client data takes a book out again.
    for event in removals.read() {
        if let Ok(owner) = owners.get(event.player) {
            owner.client.send(FellowSkillRemoved::Failure { reason: CANNOT_FIND_SKILL });
        }
    }
}

pub(super) fn shown_fellow(companions: &Companions, owner: Entity, uid: u32) -> Option<&Active> {
    companions.shown_active(owner, uid).filter(|active| active.kind == Kind::Fellow)
}
