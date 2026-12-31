//! The bar that runs while a quest item gathers something (30DA, 70DB, B0DB). `berserk_quests.rs`
//! knows the items and the places. See docs/systems/gathering.md.
use super::quest::{QuestJournal, QuestPlayerItem};
use super::recovery::Recovery;
use crate::agent::state::Moving;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::Health;
use crate::config::GameConfig;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use serde::Deserialize;
use silkroad_agent_persistence::QuestState;
use silkroad_game_base::SpawningState;
use silkroad_protocol::inventory::ItemUseRequest;
use silkroad_protocol::quest::{CancelGathering, GatheringStarted, GatheringStopped};
use std::time::Duration;

/// The shortest reuse time of these items in itemdata.txt.
const LONGEST: u64 = 5;
/// The client stops the program if it is told to close a bar that has run out. So in the last
/// moment nothing closes it any more.
const TOO_LATE: Duration = Duration::from_secs(1);
/// "Fail" without a reason of its own. The client shows one text for every number here.
const NOT_ACCEPTED: u16 = 0x181E;
/// How far somebody may be moved without having walked, in world units.
const STANDS: f32 = 1.;

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct GatheringConfig {
    pub(crate) seconds: u64,
}

impl Default for GatheringConfig {
    fn default() -> Self {
        Self { seconds: 3 }
    }
}

/// How long it takes. Without this resource every item works at once.
#[derive(Resource)]
pub(crate) struct Pace(u8);

#[derive(Component)]
pub(crate) struct Gathering {
    quest: u32,
    item: u32,
    input: ItemUseRequest,
    from: Position,
    ends: Duration,
}

/// The bar is full, so the item does its work now.
#[derive(Message)]
pub(crate) struct Gathered {
    pub(super) quest: u32,
    pub(super) item: u32,
    pub(super) request: PlayerInputEvent<ItemUseRequest>,
}

pub(super) fn install(app: &mut App) {
    app.add_message::<Gathered>().add_message::<PlayerInputEvent<CancelGathering>>().add_systems(
        Startup,
        |settings: Res<GameConfig>, mut commands: Commands| {
            if let Some(pace) = Pace::read(&settings) {
                commands.insert_resource(pace);
            }
        },
    );
}

impl Pace {
    fn read(settings: &GameConfig) -> Option<Self> {
        let seconds = settings.gathering.seconds.min(LONGEST) as u8;
        (settings.systems.gathering && seconds > 0).then_some(Self(seconds))
    }

    pub(super) fn begin(&self, quest: u32, item: u32, input: ItemUseRequest, player: &QuestPlayerItem<'_, '_>, now: Duration) -> Gathering {
        player.client().send(GatheringStarted { quest, seconds: self.0 });
        Gathering { quest, item, input, from: *player.position(), ends: now + Duration::from_secs(self.0.into()) }
    }
}

impl Gathering {
    fn can_be_closed(&self, now: Duration) -> bool {
        now + TOO_LATE < self.ends
    }
}

/// 70DB. The item stays in the bag.
pub(super) fn cancel(
    mut requests: MessageReader<PlayerInputEvent<CancelGathering>>,
    players: Query<(&Client, &Player, Option<&Gathering>), Without<Recovery>>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    // The component goes at the end of this system, so a second click still finds it.
    let mut stopped = Vec::new();
    for event in requests.read() {
        let Ok((client, player, gathering)) = players.get(event.player) else { continue };
        // A cancel can be queued just before travel. The following watch system
        // removes the bar silently while the client has no collection window.
        if player.character.state != SpawningState::Finished {
            continue;
        }
        let quest = event.input.quest;
        let runs = gathering.is_some_and(|gathering| gathering.quest == quest && gathering.can_be_closed(time.elapsed()));
        if runs && !stopped.contains(&event.player) {
            stopped.push(event.player);
            commands.entity(event.player).try_remove::<Gathering>();
            client.send(GatheringStopped::Stopped { quest });
        } else {
            client.send(GatheringStopped::Refused { code: NOT_ACCEPTED });
        }
    }
}

type Worker<'a> =
    (Entity, &'a Client, &'a Player, &'a Position, &'a Health, &'a QuestJournal, &'a Gathering, Has<Moving>, Has<Recovery>);

/// Whoever walks, dies, leaves or gives the quest up finds nothing. Being hit does not matter.
pub(super) fn watch(
    workers: Query<Worker>, time: Res<Time<Real>>, mut done: MessageWriter<Gathered>, mut commands: Commands,
) {
    let now = time.elapsed();
    for (entity, client, player, place, health, journal, gathering, moving, travelling) in &workers {
        let here = player.character.state == SpawningState::Finished && !travelling;
        let stands = place.copy_number() == gathering.from.copy_number()
            && place.gap_to(&gathering.from) <= STANDS * STANDS;
        if !here || moving || !stands || health.is_dead() || journal.state(gathering.quest) != Some(QuestState::Hunting) {
            commands.entity(entity).try_remove::<Gathering>();
            // On a loading screen the bar runs out by itself.
            if here && gathering.can_be_closed(now) {
                client.send(GatheringStopped::Stopped { quest: gathering.quest });
            }
        } else if now >= gathering.ends {
            commands.entity(entity).try_remove::<Gathering>();
            done.write(Gathered {
                quest: gathering.quest,
                item: gathering.item,
                request: PlayerInputEvent { player: entity, input: gathering.input.clone() },
            });
        }
    }
}

#[cfg(test)]
impl Pace {
    pub(super) fn for_test(seconds: u8) -> Self {
        Self(seconds)
    }
}

#[test]
fn the_time_is_bounded_and_can_be_switched_off() {
    let settings = |seconds, on| {
        let mut settings = GameConfig::default();
        settings.gathering.seconds = seconds;
        settings.systems.gathering = on;
        Pace::read(&settings).map(|pace| pace.0)
    };
    assert_eq!([settings(3, true), settings(60, true), settings(0, true), settings(3, false)], [Some(3), Some(5), None, None]);
}
