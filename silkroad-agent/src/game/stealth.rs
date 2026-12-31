//! Stealth of the rogue, invisibility of the wizard, and their detection.
//! Every viewer has its own answer. The rules follow the look that the 1.696
//! client gives other characters (009E61F0). See docs/systems/stealth.md.
use super::companions::PetKeeper;
use super::exchange::Exchanges;
use super::party::Parties;
use super::recovery::Recovery;
use super::stall::StallBanner;
use super::status::build_skill_buff;
use crate::agent::AgentSet;
use crate::agent::state::{Dead, Moving, PerformingSkill};
use crate::comp::damage::Invincible;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::{ActiveSkillBuff, ActiveStatusEffects};
use crate::comp::visibility::{Invisible, Visibility};
use crate::comp::{EntityReference, GameEntity, Health};
use crate::event::{DamageOrigin, DamageReceiveEvent};
use crate::ext::ActionIdCounter;
use crate::sync::{OtherUpdate, SynchronizationCollector, Update as Sync};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_protocol::combat::{ActionType, PerformActionUpdate, SkillRelease};
use silkroad_protocol::world::{BodyState, EntityUpdateState, SingleBuffRemoved, TimedItemBuffAdded};
use std::collections::{HashMap, HashSet};

/// Choices that the client does not settle.
mod local {
    /// The third number of `hide` is 50 on every rank and the client never
    /// prints it. The texts only say "slower". Taken as percent.
    pub const HIDE_NUMBER_IS_SLOWDOWN: bool = true;
    /// A blow that costs HP ends hiding. No text says so. Without it everybody
    /// around would see an attacker hit nobody.
    pub const BLOWS_REVEAL: bool = true;
}

/// Passive values of the rogue: longer (milliseconds) and faster (percent).
const LONGER: &str = "STDU";
const FASTER: &str = "STSP";
pub(super) const VALUES: [&str; 2] = [LONGER, FASTER];

/// Bits of `hide`, `dtt` and `dttp`. Bit 4 stands for traps.
const STEALTH: u8 = 1;
const INVISIBLE: u8 = 2;
const TRAP: u8 = 4;
const KINDS: [u8; 3] = [STEALTH, INVISIBLE, TRAP];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Detection {
    kinds: u8,
    level: u8,
    /// World units, ten to the metre. Zero is everywhere.
    radius: u16,
}

impl Detection {
    fn finds(&self, kind: u8, level: u8, distance_squared: f32) -> bool {
        self.kinds & kind != 0
            && self.level >= level
            && (self.radius == 0 || distance_squared <= f32::from(self.radius).powi(2))
    }

    /// At least as good as the other one in everything.
    fn covers(&self, other: &Detection) -> bool {
        self.kinds & other.kinds == other.kinds
            && self.level >= other.level
            && (self.radius == 0 || other.radius != 0 && self.radius >= other.radius)
    }
}

/// What a buff does to who sees whom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SightEffect {
    Hide {
        kinds: u8,
        level: u8,
        slow: u8,
        /// Moving ends it.
        still: bool,
    },
    /// `dtt`: its bearer finds hidden players.
    Detect(Detection),
    /// `dttp`: everybody near finds its bearer.
    Mark(Detection),
}

impl SightEffect {
    pub(crate) fn of(skill: &RefSkillData) -> Option<Self> {
        let radius = skill.params.iter().find_map(|param| match *param {
            SkillParam::AOE { area_type: 1, area_size, .. } => Some(area_size),
            _ => None,
        });
        skill.params.iter().find_map(|param| match param {
            SkillParam::Invisible { kind, level, unknown } if kind & (STEALTH | INVISIBLE) != 0 => Some(Self::Hide {
                kinds: *kind & (STEALTH | INVISIBLE),
                level: *level,
                slow: if local::HIDE_NUMBER_IS_SLOWDOWN { (*unknown).min(100) } else { 0 },
                // Only the text of this family says so. Its data does not differ.
                still: skill.id.starts_with("SKILL_EU_WIZARD_COLDA_INVISIBLE_A_"),
            }),
            SkillParam::Extension { tag, values } if tag == "dtt" || tag == "dttp" => {
                let [kinds, level] = values[..] else { return None };
                let found = Detection {
                    kinds: kinds as u8,
                    level: level.min(255) as u8,
                    radius: radius.unwrap_or(0),
                };
                Some(if tag == "dtt" { Self::Detect(found) } else { Self::Mark(found) })
            },
            _ => None,
        })
    }

    pub(super) fn is_hiding(skill: &RefSkillData) -> bool {
        matches!(Self::of(skill), Some(Self::Hide { .. }))
    }

    pub(super) fn is_mark(skill: &RefSkillData) -> bool {
        matches!(Self::of(skill), Some(Self::Mark(_)))
    }
}

/// Adds what the passives of the caster give to a buff that hides.
pub(super) fn improve(buff: &mut ActiveSkillBuff, skill: &RefSkillData, passives: &HashMap<String, u32>) {
    let value = |name: &str| {
        let asked = skill.params.iter().any(|p| matches!(p, SkillParam::GetValue(asked) if asked == name));
        asked.then(|| passives.get(name).copied()).flatten().unwrap_or(0)
    };
    if let Some(SightEffect::Hide { slow, .. }) = &mut buff.sight {
        *slow = slow.saturating_sub(value(FASTER).min(100) as u8);
        buff.lengthen(value(LONGER));
    }
}

fn hides(buff: &ActiveSkillBuff) -> Option<(u8, u8, u8, bool)> {
    match buff.sight {
        Some(SightEffect::Hide { kinds, level, slow, still }) => Some((kinds, level, slow, still)),
        _ => None,
    }
}

/// The part of the speed that is left while hidden.
pub(super) fn speed_share(status: &ActiveStatusEffects) -> f32 {
    let slow = status.buffs.iter().filter_map(hides).map(|(_, _, slow, _)| slow).max().unwrap_or(0);
    1.0 - f32::from(slow) / 100.0
}

/// The client hides a character with state 6 or 7 whose buffs contain a `hide`.
pub(crate) fn body_state(status: &ActiveStatusEffects) -> BodyState {
    let kinds = status.buffs.iter().filter_map(hides).fold(0, |all, (kinds, ..)| all | kinds);
    if status.is_berserk() {
        BodyState::Berserk { enhanced: false }
    } else if kinds & INVISIBLE != 0 {
        BodyState::Invisible
    } else if kinds & STEALTH != 0 {
        BodyState::Stealth
    } else {
        BodyState::None
    }
}

impl ActiveStatusEffects {
    pub(crate) fn is_hiding(&self) -> bool {
        self.buffs.iter().any(|buff| hides(buff).is_some())
    }

    /// Takes away every buff that hides, or only those that end by moving.
    /// Returns their tokens.
    pub(crate) fn end_hiding(&mut self, only_still: bool) -> Vec<u32> {
        let mut tokens = Vec::new();
        self.buffs.retain(|buff| {
            let ends = hides(buff).is_some_and(|(.., still)| still || !only_still);
            if ends {
                tokens.push(buff.token);
            }
            !ends
        });
        tokens
    }

    /// Another detection already finds everything that this one would.
    pub(super) fn detects_better(&self, skill: &RefSkillData) -> bool {
        let Some(SightEffect::Detect(new)) = SightEffect::of(skill) else { return false };
        self.buffs.iter().any(|buff| matches!(buff.sight, Some(SightEffect::Detect(old)) if old != new && old.covers(&new)))
    }
}

/// Ends hiding and tells everybody who has the player on screen.
pub(super) fn end(entity: Entity, status: &mut ActiveStatusEffects, only_still: bool, collector: &SynchronizationCollector) {
    for token in status.end_hiding(only_still) {
        collector.send_update(Sync::update_all(entity, SingleBuffRemoved { count: 1, token }));
    }
}

/// On a hidden player, where it follows the buffs (see `Hiding::settle`), and on
/// a trap in the ground.
#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct Hidden {
    /// Level for each entry of `KINDS`. Zero if not hidden this way.
    levels: [u8; 3],
    marks: Vec<Detection>,
    /// Who planted it. Their party sees the trap as well.
    planter: Option<Entity>,
}

impl Hidden {
    pub(super) const TRAP: u8 = TRAP;

    pub(super) fn trap(level: u8, planter: Entity) -> Self {
        Self { levels: [0, 0, level.max(1)], marks: Vec::new(), planter: Some(planter) }
    }

    /// The player whose party sees it anyway: the hidden one or the planter.
    pub(crate) fn friend(&self, itself: Entity) -> Entity {
        self.planter.unwrap_or(itself)
    }

    fn of(status: &ActiveStatusEffects) -> Option<Self> {
        let mut levels = [0; 3];
        for (kinds, level, ..) in status.buffs.iter().filter_map(hides) {
            for (kind, highest) in KINDS.into_iter().zip(&mut levels) {
                if kinds & kind != 0 {
                    *highest = level.max(*highest).max(1);
                }
            }
        }
        (levels != [0; 3]).then(|| Self {
            levels,
            planter: None,
            marks: status.buffs.iter().filter_map(|buff| match buff.sight {
                Some(SightEffect::Mark(mark)) => Some(mark),
                _ => None,
            }).collect(),
        })
    }

    /// A viewer at this squared distance sees through every kind.
    pub(crate) fn found(&self, detector: Option<&Detector>, distance_squared: f32) -> bool {
        KINDS.into_iter().zip(self.levels).filter(|&(_, level)| level != 0).all(|(kind, level)| {
            let own = detector.into_iter().flat_map(|detector| &detector.0);
            own.chain(&self.marks).any(|detection| detection.finds(kind, level, distance_squared))
        })
    }
}

#[cfg(test)]
impl Hidden {
    pub(crate) fn for_test() -> Self {
        Self { levels: [5, 0, 0], marks: vec![], planter: None }
    }
}

/// On a player with a detection of its own.
#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct Detector(Vec<Detection>);

impl Detector {
    fn of(status: &ActiveStatusEffects) -> Option<Self> {
        let found: Vec<_> = status.buffs.iter().filter_map(|buff| match buff.sight {
            Some(SightEffect::Detect(detection)) => Some(detection),
            _ => None,
        }).collect();
        (!found.is_empty()).then_some(Self(found))
    }
}

/// Who sees a hidden player. `visibility_update` decides it once a tick, and
/// everything else asks for its result: a request can only name a player that
/// the client of the requester has been shown.
#[derive(SystemParam)]
pub(crate) struct Sight<'w, 's> {
    hidden: Query<'w, 's, (Entity, &'static GameEntity), Or<(With<Hidden>, With<Invisible>)>>,
    views: Query<'w, 's, &'static Visibility>,
}

impl Sight<'_, '_> {
    pub(crate) fn can_see(&self, viewer: Entity, target: Entity) -> bool {
        if viewer == target {
            return true;
        }
        let Ok((_, identity)) = self.hidden.get(target) else { return true };
        self.views.get(viewer).is_ok_and(|view| view.entities_in_radius.contains(&EntityReference(target, *identity)))
    }

    /// The hidden players with their ids.
    pub(crate) fn concealed(&self) -> HashMap<u32, Entity> {
        self.hidden.iter().map(|(entity, identity)| (identity.unique_id, entity)).collect()
    }
}

/// A visible player can heal or hit a hidden one. Whoever does not see the
/// target gets no message that names it.
pub(crate) fn without_unseen(
    packet: &OtherUpdate,
    concealed: &HashMap<u32, Entity>,
    view: &crate::comp::visibility::Visibility,
    sees: impl Fn(Entity) -> bool,
) -> Option<OtherUpdate> {
    let mut packet = packet.clone();
    if concealed.is_empty() && view.unannounced.is_empty() && view.retired.is_empty() {
        return Some(packet);
    }
    let unseen = |uid: u32| view.retired.contains(&uid)
        || view.unannounced.iter().any(|entry| entry.1.unique_id == uid)
        || concealed.get(&uid).is_some_and(|&target| !sees(target));
    if let OtherUpdate::PerformActionUpdate(PerformActionUpdate::Success { target, kind, .. })
    | OtherUpdate::SkillRelease(SkillRelease::Success { target, kind, .. }) = &mut packet
    {
        if unseen(*target) {
            return None;
        }
        if let ActionType::Attack { damage } | ActionType::Charge { damage, .. } = kind {
            damage.entities.retain(|part| !unseen(part.target));
        }
    }
    Some(packet)
}

/// Things that do not go together with hiding.
#[derive(SystemParam)]
pub(super) struct Obstacles<'w, 's> {
    #[cfg(feature = "riding-horses")]
    rides: Option<Res<'w, super::mounts::Rides>>,
    exchanges: Option<Res<'w, Exchanges>>,
    others: Query<'w, 's, (Option<&'static PetKeeper>, Has<StallBanner>, Has<Recovery>)>,
}

impl Obstacles<'_, '_> {
    /// On a mount, trading, with an open stall, with a trade transport outside,
    /// berserk or on the way to another place.
    pub(super) fn forbid(&self, player: Entity, status: &ActiveStatusEffects) -> bool {
        #[cfg(feature = "riding-horses")]
        if self.rides.as_ref().is_some_and(|rides| rides.mounted(player)) {
            return true;
        }
        status.is_berserk()
            || self.exchanges.as_ref().is_some_and(|trades| trades.holds_inventory(player))
            || self.others.get(player).is_ok_and(|(pets, stall, travelling)| {
                stall || travelling || pets.is_some_and(PetKeeper::has_cargo)
            })
    }
}

#[derive(SystemParam)]
pub(super) struct Hiding<'w, 's> {
    players: Query<'w, 's, (
        Entity,
        &'static GameEntity,
        &'static mut ActiveStatusEffects,
        Option<&'static Hidden>,
        Option<&'static Detector>,
        Has<PerformingSkill>,
        Has<Moving>,
        Has<Invisible>,
        Has<Invincible>,
    ), With<Player>>,
    obstacles: Obstacles<'w, 's>,
    pets: Option<Res<'w, super::companions::Companions>>,
    collector: Res<'w, SynchronizationCollector>,
    commands: Commands<'w, 's>,
}

impl Hiding<'_, '_> {
    /// Ends hiding where it has to end and brings `Hidden`, `Detector` and the
    /// body state in line with the buffs.
    fn settle(&mut self, fought: &HashSet<Entity>) {
        for (entity, identity, mut status, hidden, detector, attacking, moving, gm_hidden, invincible) in &mut self.players {
            if status.ambush && !attacking {
                status.ambush = false;
            }
            if status.buffs.iter().all(|buff| buff.sight.is_none()) && hidden.is_none() && detector.is_none() {
                continue;
            }
            if status.is_hiding() {
                if attacking && !fought.contains(&entity) {
                    status.ambush = true;
                }
                if attacking || fought.contains(&entity) || self.obstacles.forbid(entity, &status) {
                    end(entity, &mut status, false, &self.collector);
                } else if moving {
                    end(entity, &mut status, true, &self.collector);
                }
            }
            let now = Hidden::of(&status);
            if now.as_ref() != hidden {
                // Marks alone do not change the look.
                if now.as_ref().map(|now| now.levels) != hidden.map(|old| old.levels) {
                    let state = if gm_hidden {
                        BodyState::GMInvisible
                    } else if invincible && now.is_none() {
                        BodyState::GMInvincible
                    } else {
                        body_state(&status)
                    };
                    self.collector.send_update(Sync::update_all(entity, EntityUpdateState::body(identity.unique_id, state)));
                }
                match now {
                    Some(now) => self.commands.entity(entity).try_insert(now),
                    None => self.commands.entity(entity).try_remove::<Hidden>(),
                };
            }
            let finds = Detector::of(&status);
            if finds.as_ref() != detector {
                match finds {
                    Some(finds) => self.commands.entity(entity).try_insert(finds),
                    None => self.commands.entity(entity).try_remove::<Detector>(),
                };
            }
        }
    }
}

/// An attack that starts now comes from a player whom everybody can see.
pub(super) fn before_blows(mut hiding: Hiding) {
    hiding.settle(&HashSet::new());
}

pub(super) fn after_blows(mut hiding: Hiding, mut blows: MessageReader<DamageReceiveEvent>) {
    let mut fought = HashSet::new();
    for blow in blows.read() {
        // An attack pet fights, not its owner. A fellow pet is a weapon of its owner.
        let own = match blow.attack.origin {
            DamageOrigin::Companion(uid) => hiding.pets.as_deref().is_some_and(|pets| pets.is_fellow(blow.source.0, uid)),
            _ => true,
        };
        if own {
            fought.insert(blow.source.0);
        }
        if local::BLOWS_REVEAL && blow.hits.iter().any(|hit| hit.amount > 0 && !hit.is_blocked) {
            fought.insert(blow.target.0);
        }
    }
    hiding.settle(&fought);
}

/// A finished `dttp` skill. It marks the players around its caster.
#[derive(Message)]
pub(super) struct MarkAround {
    pub caster: Entity,
    pub skill: &'static RefSkillData,
}

fn mark(
    mut casts: MessageReader<MarkAround>,
    mut players: Query<
        (Entity, &GameEntity, &Position, &Health, &mut ActiveStatusEffects),
        (With<Player>, Without<Dead>, Without<Recovery>, Without<Invisible>),
    >,
    parties: Option<Res<Parties>>,
    ids: Res<ActionIdCounter>,
    collector: Res<SynchronizationCollector>,
) {
    for cast in casts.read() {
        let Some(SightEffect::Mark(sign)) = SightEffect::of(cast.skill) else { continue };
        let Ok((_, caster, place, ..)) = players.get(cast.caster) else { continue };
        let (caster, place) = (caster.unique_id, *place);
        let party = parties.as_ref().and_then(|parties| parties.members(cast.caster)).unwrap_or(&[]);
        let mut near: Vec<_> = players
            .iter()
            .filter(|(entity, _, _, health, _)| {
                *entity != cast.caster && !party.contains(entity) && !health.is_dead()
            })
            .map(|(entity, identity, position, ..)| (place.distance_to(position), identity.unique_id, entity))
            .filter(|&(distance, ..)| distance <= f32::from(sign.radius).powi(2))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let limit = cast.skill.params.iter().find_map(|param| match *param {
            SkillParam::AOE { unknown_type: count, .. } if count > 0 => Some(usize::from(count)),
            _ => None,
        });
        near.truncate(limit.unwrap_or(usize::MAX));
        for (_, uid, entity) in near {
            let Ok((.., mut status)) = players.get_mut(entity) else { continue };
            // A friend cannot replace a strong sign with a weak one.
            if status.buffs.iter().any(|buff| matches!(buff.sight, Some(SightEffect::Mark(old)) if old != sign && old.covers(&sign))) {
                continue;
            }
            let token = match ids.next() { 0 => ids.next(), id => id };
            let buff = build_skill_buff(cast.skill, token, 0, 0);
            let (skill_id, remaining_ms) = (buff.skill_id, buff.remaining_ms);
            for token in status.add_curse(buff, caster) {
                collector.send_update(Sync::update_all(entity, SingleBuffRemoved { count: 1, token }));
            }
            collector.send_update(Sync::update_all(
                entity,
                TimedItemBuffAdded { entity: uid, skill_id, token, timer_mode: 0, remaining_ms },
            ));
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_message::<MarkAround>().add_systems(
        Update,
        (
            (mark, before_blows).chain()
                .after(super::action::handle_action)
                .after(AgentSet::Transition)
                .before(AgentSet::Execute),
            after_blows
                .after(AgentSet::Execute)
                .after(super::damage::handle_damage)
                .before(super::visibility::visibility_update),
        ),
    );
}

#[cfg(test)]
#[path = "stealth_tests.rs"]
mod tests;
