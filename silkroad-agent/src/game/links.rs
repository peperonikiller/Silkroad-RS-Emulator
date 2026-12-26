//! Links between two players (`lnks`): the damage share of warriors and Chinese
//! weapon skills, the three warrior fences and the Mana Switch of the bard. The
//! Mana Switch may also tie the bard to a monster.
//!
//! Both sides carry the buff. A link ends for both when either side dies, signs
//! out, travels, goes out of reach, cancels it or leaves the party. Damage that a
//! link moves is taken straight from the health of the other side. It is no hit,
//! so it cannot be moved again, returned or absorbed, and it never kills.
use super::toggles::{end, ended, next_token, share_class};
use crate::{
    agent::state::Dead,
    comp::{
        damage::Invincible, inventory::PlayerInventory, monster::Monster, player::Player, pos::Position,
        status::{ActiveSkillBuff, ActiveStatusEffects, Origin},
        GameEntity, Health,
    },
    ext::ActionIdCounter,
    game::{free_pvp::Fighters, party::Parties, recovery::Recovery},
    sync::SynchronizationCollector,
};
use bevy::{ecs::system::SystemParam, prelude::*};
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_protocol::combat::PerformActionError as Error;

/// What the skill does for the player it is cast on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    /// This percentage of a hit is spread over the party (`lkdd`).
    Spread(u32),
    /// The caster takes this percentage of hits of one kind (`lkdr`).
    Shield { magical: bool, percent: u32 },
    /// The caster takes this percentage of the hostility of monsters (`lkag`).
    Hostility(u32),
    /// The caster gains this percentage of the damage dealt as MP (`lkdh`).
    Mana { percent: u32, most: u32 },
    /// Whoever hits the bearer from this close may lose consciousness (`abnb`).
    Horror { reach: u32, chance: u8, level: u8, duration_ms: u32 },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Link {
    pub partner: Entity,
    /// Token of the buff on the partner.
    pub token: u32,
    /// This side cast it.
    pub caster: bool,
    pub effect: Effect,
    pub range: f32,
}

/// Effect and reach. Links of pets, warlocks and quests have other kinds.
pub(super) fn of(skill: &RefSkillData) -> Option<(Effect, f32)> {
    let (kind, range) = skill.params.iter().find_map(|param| match *param {
        SkillParam::Linked { level, distance, .. } => Some((level, distance.map_or(0, |d| d.get()))),
        _ => None,
    })?;
    let effect = skill.params.iter().find_map(|param| {
        let SkillParam::Extension { tag, values } = param else { return None };
        match (kind, tag.as_str(), &values[..]) {
            (0, "lkdd", &[percent, ..]) => Some(Effect::Spread(percent.min(100))),
            (0, "abnb", &[reach, ..]) => skill.params.iter().find_map(|param| match *param {
                SkillParam::Stun { duration, chance, level } => Some(Effect::Horror { reach, chance, level, duration_ms: duration }),
                _ => None,
            }),
            (1 | 2, "lkdr", &[mask @ (4 | 8), percent, ..]) => {
                Some(Effect::Shield { magical: mask == 8, percent: percent.min(100) })
            },
            (3, "lkag", &[percent, ..]) => Some(Effect::Hostility(percent.min(100))),
            (15, "lkdh", &[0, percent, most]) => Some(Effect::Mana { percent: percent.min(100), most }),
            _ => None,
        }
    })?;
    Some((effect, range as f32))
}

/// Why the caster cannot link to this player, who may be in the same party, or to this monster.
pub(super) fn refusal(
    skill: &RefSkillData,
    grouped: bool,
    caster: (Entity, &ActiveStatusEffects),
    target: (Entity, &ActiveStatusEffects),
) -> Option<Error> {
    let (effect, _) = of(skill)?;
    if caster.0 == target.0 || !grouped && !matches!(effect, Effect::Mana { .. }) {
        return Some(Error::InvalidTarget);
    }
    // One link of a kind on either side. The caster may move the own Mana Switch.
    let blocks = |buff: &ActiveSkillBuff| share_class(buff.buff_interference, skill.buff_interference)
        || buff.group_id == skill.group && buff.origin.link.is_some_and(|link| link.partner != caster.0);
    let own = caster.1.buffs.iter().any(|buff| share_class(buff.buff_interference, skill.buff_interference));
    (own || target.1.buffs.iter().any(blocks)).then_some(Error::BuffsIntersect)
}

/// Puts the buff on both sides.
pub(super) fn start(
    skill: &'static RefSkillData,
    caster: (Entity, u32),
    target: (Entity, u32),
    ids: &ActionIdCounter,
    collector: &SynchronizationCollector,
    mut with: impl FnMut(Entity, &mut dyn FnMut(&mut ActiveStatusEffects)),
) {
    let Some((effect, range)) = of(skill) else { return };
    let tokens = (next_token(ids), next_token(ids));
    for (bearer, partner, token, other, casts) in
        [(caster, target, tokens.0, tokens.1, true), (target, caster, tokens.1, tokens.0, false)]
    {
        with(bearer.0, &mut |status| {
            let old = end(status, |buff| buff.group_id == skill.group);
            ended(bearer.0, old, collector);
            let mut buff = super::status::build_skill_buff(skill, token, 0, 0);
            buff.origin = Origin {
                caster: caster.1,
                skill: Some(skill),
                link: Some(Link { partner: partner.0, token: other, caster: casts, effect, range }),
                ..default()
            };
            collector.send_update(buff.shown_on(bearer.0, bearer.1));
            status.buffs.push(buff);
        });
    }
}

type Linked<'w, 's> = Query<'w, 's, (
    Entity,
    &'static Position,
    &'static Health,
    &'static mut ActiveStatusEffects,
    Option<&'static PlayerInventory>,
    Has<Dead>,
    Has<Recovery>,
), (Or<(With<Player>, With<Monster>)>, With<GameEntity>)>;

/// Ends links that lost one side.
pub(super) fn run(mut players: Linked, parties: Res<Parties>, collector: Res<SynchronizationCollector>) {
    let mut over = Vec::new();
    for (entity, place, hp, status, bag, dead, away) in &players {
        for buff in &status.buffs {
            let Some(link) = buff.origin.link else { continue };
            let holds = !dead && !away && !hp.is_dead()
                && players.get(link.partner).is_ok_and(|(_, there, _, other, ..)| {
                    other.buffs.iter().any(|buff| buff.token == link.token)
                        && place.distance_to(there) <= link.range.powi(2)
                })
                // "Only while holding a harp" is in the text of the Mana Switch alone.
                && match link.effect {
                    Effect::Mana { .. } => !link.caster || bag.is_none_or(|bag| buff.origin.skill
                        .is_none_or(|skill| super::attack::check_hands(skill, bag).is_ok())),
                    _ => parties.members(entity).is_some_and(|group| group.contains(&link.partner)),
                };
            if !holds {
                over.extend([(entity, buff.token), (link.partner, link.token)]);
            }
        }
    }
    for (entity, token) in over {
        if let Ok((_, _, _, mut status, ..)) = players.get_mut(entity) {
            let gone = end(&mut status, |buff| buff.token == token);
            ended(entity, gone, &collector);
        }
    }
}

/// Who else pays for a hit.
#[derive(SystemParam)]
pub(crate) struct Carriers<'w, 's> {
    parties: Option<Res<'w, Parties>>,
    places: Query<'w, 's, (&'static Position, Has<Invincible>), (With<Player>, Without<Dead>, Without<Recovery>)>,
}

/// Percentages of one hit that go elsewhere, with the health that is left there.
#[derive(Default)]
pub(crate) struct Shares {
    shield: Vec<(usize, u32)>,
    spread: Option<(u32, Vec<usize>)>,
    pub carriers: Vec<(Entity, u32, u32)>,
}

impl Carriers<'_, '_> {
    /// `health` returns the current health. The attacker has to be allowed to
    /// harm a carrier, or the damage stays where it is.
    pub(crate) fn of(
        &self,
        (attacker, victim): (Entity, Entity),
        status: &ActiveStatusEffects,
        magical: bool,
        fighters: &Fighters,
        health: impl Fn(Entity) -> Option<u32>,
    ) -> Shares {
        let mut shares = Shares::default();
        let mut carrier = |entity: Entity, range: f32| {
            let ((here, _), (there, invincible)) = (self.places.get(victim).ok()?, self.places.get(entity).ok()?);
            if entity == victim || invincible || here.distance_to(there) > range.powi(2) || !fighters.rule_allows(attacker, entity) {
                return None;
            }
            if let Some(at) = shares.carriers.iter().position(|(known, ..)| *known == entity) {
                return Some(at);
            }
            // The last point of health stays, so nobody dies of it.
            let spare = health(entity)?.checked_sub(1)?;
            shares.carriers.push((entity, spare, 0));
            Some(shares.carriers.len() - 1)
        };
        let mut shield = Vec::new();
        let mut spread = None;
        for link in status.buffs.iter().filter_map(|buff| buff.origin.link).filter(|link| !link.caster) {
            match link.effect {
                Effect::Shield { magical: kind, percent } if kind == magical => {
                    shield.extend(carrier(link.partner, link.range).map(|at| (at, percent)));
                },
                Effect::Spread(percent) => {
                    let group = self.parties.as_ref().and_then(|parties| parties.members(victim)).unwrap_or_default();
                    spread = Some((percent, group.iter().filter_map(|&member| carrier(member, link.range)).collect()));
                },
                _ => {},
            }
        }
        (shares.shield, shares.spread) = (shield, spread);
        shares
    }
}

impl Shares {
    /// Moves parts of this hit and returns what the victim keeps. Nothing is
    /// lost: what a carrier cannot take stays with the victim.
    pub(crate) fn divide(&mut self, hit: u32) -> u32 {
        let mut left = hit;
        let part = |amount: u32, percent: u32| (u64::from(amount) * u64::from(percent) / 100) as u32;
        let mut give = |at: usize, amount: u32, left: &mut u32| {
            let (_, spare, taken) = &mut self.carriers[at];
            let moved = amount.min(*spare).min(*left);
            *spare -= moved;
            *taken += moved;
            *left -= moved;
        };
        for &(at, percent) in &self.shield {
            give(at, part(left, percent), &mut left);
        }
        if let Some((percent, members)) = &self.spread {
            // Evenly over everybody in reach, the victim included.
            let each = part(left, *percent) / (members.len() as u32 + 1);
            for &at in members {
                give(at, each, &mut left);
            }
        }
        left
    }
}

/// The other side of a link that this fighter received.
pub(crate) fn received(status: &ActiveStatusEffects) -> impl Iterator<Item = (Entity, Effect)> + '_ {
    status.buffs.iter().filter_map(|buff| buff.origin.link).filter(|link| !link.caster)
        .map(|link| (link.partner, link.effect))
}
