//! Which events are open now, and the two NPCs that hold them.
use super::schedule::{self, Opening};
use super::talk::Topic;
use crate::comp::npc::NPC;
use crate::comp::GameEntity;
use crate::config::GameConfig;
use crate::world::WorldData;
use bevy::prelude::*;
use chrono::NaiveDateTime;
use silkroad_data::DataEntry;
use silkroad_protocol::christmas::NPC_MENU_BIT_SOCKS;
use std::time::Duration;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Host {
    /// NPC_CH_EVENT_CLOWN_BALLOON
    CarnivalManager,
    /// NPC_CH_EVENT_KISAENG1. The texts of the socks and of the prize draw name her.
    SoOk,
}

/// The NPC talks about an event now, so its usual conversation waits.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HoldsEvent(pub(super) Topic);

#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Doors {
    pub(super) balloon: Option<Opening>,
    pub(super) socks: Option<Opening>,
    pub(super) draw: Option<Opening>,
}

impl Doors {
    pub(super) fn at(settings: &GameConfig, now: NaiveDateTime) -> Self {
        let (systems, events) = (&settings.systems, &settings.events);
        let (balloon, socks, draw) = (&events.balloon, &events.christmas_socks, &events.prize_draw);
        Self {
            balloon: (systems.balloon_event && balloon.planned()).then(|| balloon.schedule.current(now)).flatten(),
            socks: (systems.christmas_socks && socks.planned()).then(|| socks.schedule.current(now)).flatten(),
            draw: (systems.prize_draw && draw.planned()).then(|| draw.schedule.current(now)).flatten(),
        }
    }

    pub(super) fn topic(&self, host: Host) -> Option<Topic> {
        match host {
            Host::CarnivalManager => self.balloon.map(|_| Topic::Balloon),
            Host::SoOk => self.draw.map(|_| Topic::Draw),
        }
    }
}

pub(super) fn host(code: &str) -> Option<Host> {
    match code {
        "NPC_CH_EVENT_CLOWN_BALLOON" => Some(Host::CarnivalManager),
        "NPC_CH_EVENT_KISAENG1" => Some(Host::SoOk),
        _ => None,
    }
}

pub(super) fn label(npcs: Query<(Entity, &GameEntity), Added<NPC>>, mut cmd: Commands) {
    for (npc, identity) in &npcs {
        let data = WorldData::characters().find_id(identity.ref_id);
        if let Some(host) = data.and_then(|data| host(data.code())) {
            cmd.entity(npc).insert(host);
        }
    }
}

/// Look at the clock once a second and change what the NPCs offer.
pub(super) fn watch(
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut doors: ResMut<Doors>,
    mut next: Local<Duration>,
    mut npcs: Query<(Entity, &Host, &mut NPC, Option<&HoldsEvent>)>,
    mut cmd: Commands,
) {
    if time.elapsed() >= *next {
        *next = time.elapsed() + Duration::from_secs(1);
        let now = Doors::at(&settings, schedule::now());
        doors.set_if_neq(now);
    }
    for (entity, host, mut npc, held) in &mut npcs {
        let topic = doors.topic(*host);
        if held.map(|held| held.0) != topic {
            match topic {
                Some(topic) => cmd.entity(entity).insert(HoldsEvent(topic)),
                None => cmd.entity(entity).remove::<HoldsEvent>(),
            };
        }
        let bit = 1u64 << NPC_MENU_BIT_SOCKS;
        let shown = npc.option_mask & bit != 0;
        let wanted = *host == Host::SoOk && doors.socks.is_some();
        if shown != wanted {
            npc.option_mask ^= bit;
        }
    }
}
