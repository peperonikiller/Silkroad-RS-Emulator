use crate::comp::player::Player;
use crate::comp::pos::Position;
use bevy::prelude::*;
use cgmath::MetricSpace;
use silkroad_definitions::Region;
use silkroad_game_base::GlobalLocation;
use std::collections::HashSet;

#[derive(Default, Resource)]
pub(crate) struct PlayerActivity {
    set: HashSet<Region>,
    /// A floor of the tomb is as large as hundreds of field regions, so distance counts there.
    in_dungeons: Vec<GlobalLocation>,
}

/// How near a player must be to wake a part of a dungeon, and how far away it falls asleep again.
/// A field region and its neighbours reach about as far. Local choice.
const DUNGEON_WAKE: f32 = 2500.0;
const DUNGEON_SLEEP: f32 = 3500.0;

impl PlayerActivity {
    pub(crate) fn is_region_active(&self, region: &Region) -> bool {
        self.set.contains(region)
    }

    pub(crate) fn is_dungeon_part_active(&self, place: GlobalLocation, awake: bool) -> bool {
        let reach = if awake { DUNGEON_SLEEP } else { DUNGEON_WAKE };
        self.in_dungeons.iter().any(|player| player.0.distance2(place.0) <= reach * reach)
    }

    pub(crate) fn active_regions(&self) -> impl Iterator<Item = Region> + '_ {
        self.set.iter().copied()
    }
}

pub(crate) fn update_player_activity(mut activity: ResMut<PlayerActivity>, query: Query<&Position, With<Player>>) {
    activity.set = query.iter().map(|pos| pos.position().region()).collect();
    let dungeons = query.iter().map(Position::location).filter(|place| place.region().is_dungeon());
    activity.in_dungeons = dungeons.collect();
}
