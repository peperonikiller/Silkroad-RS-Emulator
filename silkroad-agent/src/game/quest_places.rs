//! Places for the quest monsters that stand nowhere in the client data. All of them are local
//! choices, see docs/npc-quests.md. tools/more_quests.py reads the same file.
use crate::config::SystemsConfig;
use crate::ext::NpcPositionList;
use silkroad_data::npc_pos::NpcPosition;

const PLACES: &str = include_str!("../../data/local-quest-places.tsv");

/// The Roc and how much health it has here. The client data says 1,451,891,045, more than any party
/// could take from it. Local choice: as much as Devil Shaitan, who stands next to it.
const ROC: (u32, u32) = (3877, 114_709_499);

/// The health of a boss that appears.
pub(crate) fn health(monster: u32, published: u32) -> u32 {
    if monster == ROC.0 { published.min(ROC.1) } else { published }
}

/// The bosses among them, in the form of world-uniques-1696.tsv: seven columns.
pub(crate) fn bosses() -> impl Iterator<Item = &'static str> {
    PLACES.lines().filter(|line| line.split('\t').count() == 7)
}

#[cfg(test)]
pub(crate) fn is_boss(monster: u32) -> bool {
    bosses().any(|line| line.split('\t').next().and_then(|id| id.parse().ok()) == Some(monster))
}

/// Adds them to the places that the spawns and the quests look at.
pub(crate) fn add(systems: &SystemsConfig, npcs: &mut NpcPositionList) {
    if systems.quest_places {
        npcs.extend(PLACES.lines().map(place));
    }
}

fn place(line: &str) -> NpcPosition {
    let row: Vec<&str> = line.split('\t').collect();
    let axis = |column: usize| row[column].parse().expect("a coordinate");
    NpcPosition {
        npc_id: row[0].parse().expect("a monster"),
        region: row[1].parse().expect("a region"),
        x: axis(2),
        y: axis(3),
        z: axis(4),
    }
}

#[cfg(test)]
#[path = "quest_places_tests.rs"]
mod tests;
