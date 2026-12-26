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
    /// The same with the number of the copy of the map.
    in_copies: HashSet<(u32, Region)>,
    /// A floor of the tomb is as large as hundreds of field regions, so distance counts there.
    in_dungeons: Vec<(u32, GlobalLocation)>,
}

/// How near a player must be to wake a part of a dungeon, and how far away it falls asleep again.
/// A field region and its neighbours reach about as far. Local choice.
const DUNGEON_WAKE: f32 = 2500.0;
const DUNGEON_SLEEP: f32 = 3500.0;

impl PlayerActivity {
    pub(crate) fn is_region_active(&self, region: &Region) -> bool {
        self.set.contains(region)
    }

    pub(crate) fn is_dungeon_part_active(&self, place: &Position, awake: bool) -> bool {
        let reach = if awake { DUNGEON_SLEEP } else { DUNGEON_WAKE };
        self.in_dungeons.iter().any(|(copy, player)| {
            *copy == place.copy_number() && player.0.distance2(place.location().0) <= reach * reach
        })
    }

    /// The regions with players in them. 0 is the open world, any other number a copy of a map.
    pub(crate) fn active_regions(&self) -> impl Iterator<Item = (u32, Region)> + '_ {
        self.in_copies.iter().copied()
    }
}

pub(crate) fn update_player_activity(mut activity: ResMut<PlayerActivity>, query: Query<&Position, With<Player>>) {
    activity.set = query.iter().map(|pos| pos.position().region()).collect();
    activity.in_copies = query.iter().map(|pos| (pos.copy_number(), pos.position().region())).collect();
    let dungeons = query.iter().filter(|pos| pos.location().region().is_dungeon())
        .map(|pos| (pos.copy_number(), pos.location()));
    activity.in_dungeons = dungeons.collect();
}
