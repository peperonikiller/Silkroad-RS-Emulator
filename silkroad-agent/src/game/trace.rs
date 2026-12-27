//! Trace mark of the rogue (`hntp`). The caster sees on both maps where the
//! marked player is. Nobody else hears of it, the marked player included.
//! See docs/systems/transformations.md.
use crate::{
    agent::state::Dead,
    comp::{net::Client, player::Player, pos::Position, EntityReference, GameEntity},
    ext::ActionIdCounter,
    game::{jobs::Dress, recovery::Recovery, stealth::Sight, toggles::next_token},
    input::PlayerInputEvent,
};
use bevy::prelude::*;
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_protocol::{
    combat::{DoActionType, PerformAction},
    movement::Position as Place,
    world::{SingleBuffRemoved, TracePosition, TraceStarted},
};
use std::{collections::HashMap, time::Duration};

/// Local choice. No text and no message says how often the place is renewed.
const INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Mark {
    /// World units, ten to the metre.
    range: f32,
    most: usize,
    lasts: Duration,
}

impl Mark {
    fn of(skill: &RefSkillData) -> Option<Self> {
        skill.params.iter().find(|param| matches!(param, SkillParam::Extension { tag, .. } if tag == "hntp"))?;
        let (range, most) = skill.params.iter().find_map(|param| match *param {
            SkillParam::Linked { distance, max_links, .. } => Some((distance?.get() as f32, max_links.max(1).into())),
            _ => None,
        })?;
        let lasts = skill.params.iter().find_map(|param| match *param {
            SkillParam::Duration(ms) => Some(Duration::from_millis(ms.into())),
            _ => None,
        })?;
        Some(Self { range, most, lasts })
    }
}

pub(super) fn marks(skill: &RefSkillData) -> bool {
    Mark::of(skill).is_some()
}

/// A finished cast. The action handler has checked target, range and price.
#[derive(Message)]
pub(super) struct Put {
    pub caster: Entity,
    pub target: Entity,
    pub skill: &'static RefSkillData,
}

struct Trace {
    target: EntityReference,
    /// What the caster was told. A job outfit changes it.
    name: String,
    token: u32,
    skill: u32,
    range: f32,
    until: Duration,
    next: Duration,
    told: Option<Place>,
}

/// The marks of each caster, the oldest first. They end with the session.
#[derive(Resource, Default)]
pub(super) struct Traces(HashMap<Entity, Vec<Trace>>);

fn moved(old: Option<&Place>, new: &Place) -> bool {
    old.is_none_or(|old| (old.region, old.pos_x, old.pos_y, old.pos_z) != (new.region, new.pos_x, new.pos_y, new.pos_z))
}

type Marked<'w, 's> = Query<'w, 's, (&'static GameEntity, &'static Player, &'static Position, Dress, Has<Recovery>), Without<Dead>>;

pub(super) fn run(
    mut puts: MessageReader<Put>,
    mut requests: MessageReader<PlayerInputEvent<PerformAction>>,
    mut traces: ResMut<Traces>,
    casters: Query<(&Client, &Position), (With<Player>, Without<Dead>, Without<Recovery>)>,
    clients: Query<&Client>,
    marked: Marked,
    sight: Sight,
    time: Res<Time>,
    ids: Res<ActionIdCounter>,
) {
    let now = time.elapsed();
    let end = |client: &Client, trace: &Trace| client.send(SingleBuffRemoved { count: 1, token: trace.token });
    for request in requests.read() {
        let (skill, token) = match request.input {
            PerformAction::Do(DoActionType::CancelLink { ref_id, token }) => (ref_id, Some(token)),
            PerformAction::Do(DoActionType::CancelBuff { ref_id, target }) => (ref_id, target.link_token()),
            _ => continue,
        };
        let (Some(own), Ok(client)) = (traces.0.get_mut(&request.player), clients.get(request.player)) else { continue };
        own.retain(|trace| {
            let stays = trace.skill != skill || token.is_some_and(|token| token != trace.token);
            if !stays {
                end(client, trace);
            }
            stays
        });
    }
    for put in puts.read() {
        let (Some(mark), Ok((client, _)), Ok((identity, player, _, dress, false))) =
            (Mark::of(put.skill), casters.get(put.caster), marked.get(put.target))
        else {
            continue;
        };
        let own = traces.0.entry(put.caster).or_default();
        let target = EntityReference(put.target, *identity);
        // A second mark on the same player renews the first. One too many ends the oldest.
        if let Some(at) = own.iter().position(|trace| trace.target == target) {
            end(client, &own.remove(at));
        }
        while own.len() >= mark.most {
            end(client, &own.remove(0));
        }
        let token = next_token(&ids);
        // The name that everybody sees, so an alias stays an alias.
        let name = dress.public_name(&player.character.name);
        client.send(TraceStarted {
            skill_id: put.skill.ref_id,
            token,
            target: identity.unique_id,
            name: name.clone(),
        });
        own.push(Trace {
            target,
            name,
            token,
            skill: put.skill.ref_id,
            range: mark.range,
            until: now + mark.lasts,
            next: now,
            told: None,
        });
    }
    traces.0.retain(|&caster, own| {
        // Without a client there is nobody to tell.
        let Ok(client) = clients.get(caster) else { return false };
        let here = casters.get(caster).ok().map(|(_, place)| place);
        own.retain_mut(|trace| {
            // Another name on the same mark would tell who is behind an alias. So
            // it ends with the change, also in the middle of a loading screen.
            let target = marked.get(trace.target.0).ok().filter(|(identity, player, _, dress, _)|
                **identity == trace.target.1 && dress.public_name(&player.character.name) == trace.name);
            let (Some(here), Some((identity, _, place, _, loading)), true) = (here, target, now < trace.until) else {
                end(client, trace);
                return false;
            };
            // The place is only settled once the target has arrived.
            if loading {
                return true;
            }
            if here.distance_to(place) > trace.range.powi(2) {
                end(client, trace);
                return false;
            }
            // Hiding beats the mark, unless the caster finds the hidden player anyway.
            if now >= trace.next && sight.can_see(caster, trace.target.0) {
                let new = place.as_protocol();
                if moved(trace.told.as_ref(), &new) {
                    client.send(TracePosition { position: new, entity: identity.unique_id });
                    trace.told = Some(new);
                    trace.next = now + INTERVAL;
                }
            }
            true
        });
        !own.is_empty()
    });
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Traces>()
        .add_message::<Put>()
        .add_systems(Update, run.after(super::damage::handle_damage));
}

#[cfg(test)]
#[path = "trace_tests.rs"]
mod tests;
