use super::{party::Parties, recovery::Recovery};
use crate::{
    agent::state::Dead,
    comp::{exp::Leveled, net::Client, player::Player, pos::Position, status::{ActiveSkillBuff, ActiveStatusEffects}},
    event::ClientDisconnectedEvent,
    ext::{ActionIdCounter, Navmesh},
};
use bevy::{ecs::system::SystemParam, prelude::*};
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_protocol::party::{InvitationAnswer, PartyInvitation};
use std::{collections::HashMap, time::Duration};

#[derive(Clone, Copy)]
pub(super) struct Restore(pub u32, pub u8, pub u32, pub u8);
impl Restore {
    pub fn points(flat: u32, pct: u8, max: u32) -> u32 {
        (u64::from(flat) + u64::from(max) * u64::from(pct) / 100).min(max.into()) as u32
    }
}
// Keep the skill's linked status with the offer until consent and world reset.
#[derive(Clone, Copy)]
pub(super) struct RevivalEffect {
    pub vitals: Restore,
    /// Percent of the lost experience that comes back.
    pub experience: u8,
    pub followup: Option<u32>,
}
#[derive(Resource, Default)]
pub(crate) struct Offers(HashMap<Entity, (Duration, RevivalEffect)>);
impl Offers {
    pub(crate) fn has_prompt(&self, target: Entity, now: Duration) -> bool {
        self.0.get(&target).is_some_and(|(deadline, _)| *deadline > now)
    }

    pub(super) fn answer(&mut self, e: Entity, now: Duration, response: InvitationAnswer) -> Option<RevivalEffect> {
        let (expiry, restore) = self.0.remove(&e)?;
        (now < expiry && matches!(response, InvitationAnswer::Accept { answer: 1 })).then_some(restore)
    }
    pub fn clear(&mut self, e: Entity) {
        self.0.remove(&e);
    }
}
/// A buff whose end costs HP and MP stays with a character who signs out. Its
/// time runs on. Without this, signing out would spare the price.
/// Only in memory: a restart of the agent forgets it.
#[derive(Resource, Default)]
pub(crate) struct Kept(HashMap<u32, Vec<(Duration, ActiveSkillBuff)>>);

impl Kept {
    fn store(&mut self, character: u32, status: &ActiveStatusEffects, now: Duration) {
        let buffs: Vec<_> = status.buffs.iter()
            .filter(|buff| buff.mods.end_loss_pct != (0, 0))
            .map(|buff| (now + Duration::from_millis(buff.remaining_ms.into()), buff.clone()))
            .collect();
        if !buffs.is_empty() {
            self.0.insert(character, buffs);
        }
    }

    /// Puts them back. One that ran out meanwhile ends a second later, with its price.
    pub(super) fn restore(&mut self, character: u32, status: &mut ActiveStatusEffects, now: Duration, ids: &ActionIdCounter) {
        for (end, mut buff) in self.0.remove(&character).unwrap_or_default() {
            buff.remaining_ms = end.saturating_sub(now).as_millis().clamp(1_000, u32::MAX as u128 - 1) as u32;
            buff.token = super::toggles::next_token(ids);
            status.add_or_replace_buff(buff);
        }
    }
}

pub(super) fn keep(
    mut left: MessageReader<ClientDisconnectedEvent>,
    players: Query<(&Player, &ActiveStatusEffects)>,
    time: Res<Time<Real>>,
    mut kept: ResMut<Kept>,
) {
    for event in left.read() {
        if let Ok((player, status)) = players.get(event.0) {
            kept.store(player.character.id, status, time.elapsed());
        }
    }
}

pub(crate) fn is_followup(code: &str) -> bool {
    code.starts_with("SKILL_EU_CLERIC_REBIRTHA_SPECIAL_") && code.contains("_BUFF_")
}
pub(super) struct Cast {
    pub target: u32,
    pub recipients: Vec<Entity>,
    pub group: bool,
    pub radius: u16,
    pub cap: u8,
    pub restore: RevivalEffect,
}
impl Cast {
    fn invitation(&self, inviter: u32) -> PartyInvitation {
        // In 1.696 only the Cleric's special resurrection ranks carry rmut.
        if self.restore.followup.is_some() {
            PartyInvitation::SpecialResurrection { inviter }
        } else {
            PartyInvitation::Resurrection { inviter }
        }
    }

    pub fn new(skill: &RefSkillData, target: u32, cap: u8) -> Option<Self> {
        let restore = skill.params.iter().find_map(|p| match *p {
            SkillParam::Heal {
                hp_abs,
                hp_percentage,
                mp_abs,
                mp_percentage,
            } => Some(Restore(hp_abs, hp_percentage, mp_abs, mp_percentage)),
            _ => None,
        })?;
        let area = skill.params.iter().find_map(|p| match *p {
            SkillParam::AOE { area_size, .. } => Some(area_size),
            _ => None,
        });
        Some(Self {
            target,
            recipients: vec![],
            group: area.is_some(),
            radius: area.unwrap_or(skill.range),
            cap,
            restore: RevivalEffect {
                vitals: restore,
                experience: skill.params.iter().find_map(|p| match *p {
                    SkillParam::Resurrect { experience_restore, .. } => Some(experience_restore),
                    _ => None,
                }).unwrap_or(0),
                followup: skill.params.iter().find_map(|p| match p {
                    SkillParam::Extension { tag, values } if tag == "rmut" => values.first().copied(),
                    _ => None,
                }),
            },
        })
    }
}
#[derive(SystemParam)]
pub(crate) struct Revival<'w, 's> {
    offers: ResMut<'w, Offers>,
    exchanges: Res<'w, super::exchange::Exchanges>,
    dead: Query<'w, 's, (&'static Client, &'static Leveled), (With<Dead>, With<Player>, Without<Recovery>, Without<super::arena::Contestant>)>,
    parties: Res<'w, Parties>,
    guilds: Res<'w, crate::chat::guild::Directory>,
}
impl Revival<'_, '_> {
    pub fn expire(&mut self, now: Duration) {
        self.offers
            .0
            .retain(|e, (expires, _)| now < *expires && self.dead.contains(*e));
    }
    pub fn candidates(&self, e: Entity, target: Option<Entity>, group: bool) -> Vec<Entity> {
        if group {
            self.parties.members(e).unwrap_or_default().to_vec()
        } else {
            target.into_iter().collect()
        }
    }
    pub(super) fn valid(&self, actor: Entity, e: Entity, cast: &Cast, pos: &Query<&mut Position>, nav: &Navmesh) -> bool {
        let (Ok(from), Ok(to), Ok((_, level))) = (pos.get(actor), pos.get(e), self.dead.get(e)) else {
            return false;
        };
        actor != e
            && level.current_level() <= cast.cap
            && !self.offers.0.contains_key(&e)
            && !self.exchanges.busy(e)
            && !self.parties.has_prompt(e)
            && !self.guilds.has_prompt(e)
            && (!cast.group || self.parties.members(actor).is_some_and(|m| m.contains(&e)))
            && from.distance_to(to) <= f32::from(cast.radius).powi(2)
            && nav.clear_segment(from, to, |_| true)
    }
    pub(super) fn release(
        &mut self,
        actor: Entity,
        uid: u32,
        cast: &Cast,
        pos: &Query<&mut Position>,
        nav: &Navmesh,
        now: Duration,
    ) {
        for &e in &cast.recipients {
            if self.valid(actor, e, cast, pos, nav) {
                self.offers.0.insert(e, (now + Duration::from_secs(30), cast.restore));
                self.dead.get(e).unwrap().0.send(cast.invitation(uid));
            }
        }
    }
}
#[cfg(test)]
#[path = "revival_tests.rs"]
mod tests;

#[test]
fn revival_consent_is_single_use_and_expires() {
    let mut offers = Offers::default();
    let e = Entity::PLACEHOLDER;
    let end = Duration::from_secs(30);
    for (answer, now, ok) in [(0, 0, false), (1, 30, false), (1, 29, true)] {
        offers.0.insert(
            e,
            (
                end,
                RevivalEffect {
                    vitals: Restore(152, 0, 152, 0),
                    experience: 0,
                    followup: Some(10275),
                },
            ),
        );
        assert_eq!(
            offers
                .answer(e, Duration::from_secs(now), InvitationAnswer::Accept { answer })
                .and_then(|effect| effect.followup),
            ok.then_some(10275)
        );
        assert!(
            offers
                .answer(e, Duration::ZERO, InvitationAnswer::Accept { answer: 1 })
                .is_none()
        );
    }
    assert_eq!(Restore::points(0, 20, 1200), 240);
    assert_eq!(Restore::points(3233, 0, 1500), 1500);
}
