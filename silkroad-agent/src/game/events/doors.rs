//! Which events are open now, and the two NPCs that hold them.
use super::schedule::Opening;
use super::talk::Topic;
use crate::comp::npc::NPC;
use crate::comp::GameEntity;
use crate::config::GameConfig;
use crate::world::WorldData;
use bevy::prelude::*;
use chrono::NaiveDateTime;
use silkroad_data::DataEntry;
use std::time::Duration;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Host {
    /// NPC_CH_EVENT_CLOWN_BALLOON
    CarnivalManager,
    /// NPC_CH_EVENT_KISAENG1. The texts of the prize draw name her.
    SoOk,
    Genie,
}

/// The NPC talks about an event now, so its usual conversation waits.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HoldsEvent(pub(super) Topic);

#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Doors {
    pub(super) balloon: Option<Opening>,
    pub(super) giveaway: Option<Opening>,
    pub(super) draw: Option<Opening>,
    pub(super) socks: bool,
}

impl Doors {
    #[cfg(test)]
    pub(super) fn at(settings: &GameConfig, now: NaiveDateTime) -> Self {
        Self::scheduled(settings, now, None, 0)
    }

    pub(super) fn scheduled(settings: &GameConfig, now: NaiveDateTime, managed: Option<super::seasonal::Carnival>, ms: i64) -> Self {
        let (systems, events) = (&settings.systems, &settings.events);
        let (balloon, draw) = (&events.balloon, &events.prize_draw);
        use chrono::Timelike;
        let balloon = (systems.balloon_event && balloon.planned())
            .then(|| match managed {
                Some(event) => event.window(ms).and_then(|(window, active)| active.then_some(window)),
                None => balloon.schedule.current(now),
            })
            .flatten();
        let giveaway = balloon.filter(|_| now.minute() >= 50).map(|window| {
            let start = now.date().and_hms_opt(now.hour(), 50, 0).unwrap();
            Opening {
                start,
                end: window.end.min(start + chrono::Duration::minutes(10)),
            }
        });
        Self {
            balloon,
            giveaway,
            socks: events.christmas_socks.open(now),
            draw: (systems.prize_draw && draw.planned())
                .then(|| draw.schedule.current(now))
                .flatten(),
        }
    }

    pub(super) fn topic(&self, host: Host) -> Option<Topic> {
        match host {
            Host::CarnivalManager => self.balloon.map(|_| Topic::Balloon),
            Host::Genie => Some(Topic::Genie(0)),
            Host::SoOk => self.draw.map(|_| Topic::Draw),
        }
    }
}

pub(super) fn host(code: &str) -> Option<Host> {
    match code {
        "NPC_CH_EVENT_CLOWN_BALLOON" => Some(Host::CarnivalManager),
        "NPC_GACHA_LAMP_GENIE" => Some(Host::Genie),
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
    seasons: Option<Res<super::seasonal::Seasonal>>,
    mut doors: ResMut<Doors>,
    mut next: Local<Duration>,
    npcs: Query<(Entity, &Host, Option<&HoldsEvent>)>,
    mut menus: Query<&mut NPC>,
    mut cmd: Commands,
) {
    let managed = seasons.as_deref().and_then(super::seasonal::Seasonal::carnival);
    if managed.is_some() || time.elapsed() >= *next {
        *next = time.elapsed() + Duration::from_secs(1);
        let clock = chrono::Local::now();
        let now = Doors::scheduled(&settings, clock.naive_local(), managed, clock.timestamp_millis());
        doors.set_if_neq(now);
    }
    for (entity, host, held) in &npcs {
        if *host == Host::SoOk {
            if let Ok(mut npc) = menus.get_mut(entity) {
                let updated = super::christmas::menu(npc.option_mask, doors.socks);
                if npc.option_mask != updated {
                    npc.option_mask = updated;
                }
            }
        }
        let mask = seasons.as_ref().map_or(0, |s| s.menu());
        let topic = if *host == Host::SoOk && mask != 0 {
            Some(Topic::Seasonal(mask, doors.draw.is_some()))
        } else {
            doors.topic(*host)
        };
        if held.map(|held| held.0) != topic {
            match topic {
                Some(topic) => cmd.entity(entity).insert(HoldsEvent(topic)),
                None => cmd.entity(entity).remove::<HoldsEvent>(),
            };
        }
    }
}
