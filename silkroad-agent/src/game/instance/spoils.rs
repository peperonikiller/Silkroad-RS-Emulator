//! What a won battlefield gives. The client says "Rewards not released during match"
//! (`UIIT_MSG_MUHAN_JOIN_WINDOW_DESCRIPTION_*`) and after the victory "Please get the items around
//! the box" (`UIIT_MSG_WAVE_CLEAR`). An announcement of 2012 names EXP, twice the skill EXP and gold.
//! No source has an amount. Here it is what the monsters of the fight are worth elsewhere,
//! and the EXP times the ratio of the battlefield.
use super::Instances;
use crate::comp::exp::Leveled;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{EntityReference, GameEntity};
use crate::config::GameConfig;
use crate::game::combat_stats::highest_mastery_level;
use crate::game::drop::SpawnDrop;
use crate::game::events::seasonal::Seasonal;
use crate::game::exp::{fight_worth, ReceiveExperienceEvent};
use crate::game::loot::LootResource;
use bevy::prelude::*;
use silkroad_data::DataEntry;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_game_base::{GlobalLocation, Item, ItemTypeData, Vector2Ext};
use silkroad_loot::Kill;

/// Twice the skill EXP, as the announcement says.
const SKILL_FACTOR: f32 = 2.;
/// Local choice. Six metres around the stone, so that not everything lies in one place.
const SPREAD: f32 = 60.;

/// REF_STRUCT_GUARD_REWARD_EXP_RATIO in gameworldconfigdata.txt.
fn ratio(battlefield: &str) -> f32 {
    match battlefield {
        "solo-75" => 2.,
        "solo-85" => 2.6,
        "solo-95" => 3.8,
        "solo-105" => 4.1,
        "party-75" | "party-85" => 1.7,
        "party-95" => 2.2,
        "party-105" => 3.,
        _ => 1.,
    }
}

impl Instances {
    /// Whether the monsters of this copy give nothing, because the victory pays.
    pub(crate) fn withholds(&self, copy: u32) -> bool {
        self.copies.get(&copy).is_some_and(|copy| copy.fight.is_some())
    }
}

pub(super) fn pay(
    mut instances: ResMut<Instances>,
    players: Query<(Entity, &GameEntity, &Position, &Leveled, Option<&MasteryKnowledge>), With<Player>>,
    settings: Res<GameConfig>,
    season: Option<Res<Seasonal>>,
    tables: Option<Res<LootResource>>,
    mut gains: MessageWriter<ReceiveExperienceEvent>,
    mut drops: MessageWriter<SpawnDrop>,
) {
    if !instances.copies.values().any(|copy| copy.news.unpaid) {
        return;
    }
    let boost = season.map_or(1., |season| season.multiplier());
    for (&number, copy) in &mut instances.copies {
        if !std::mem::take(&mut copy.news.unpaid) {
            continue;
        }
        let Some(fight) = copy.fight.clone() else { continue };
        let winners: Vec<_> = players.iter().filter(|(_, _, place, ..)| place.copy_number() == number).collect();
        if winners.is_empty() || fight.prey.is_empty() {
            continue;
        }
        let ratio = boost * ratio(copy.arena.name);
        let rates = (settings.drop.experience * ratio, settings.drop.sp_experience * ratio * SKILL_FACTOR);
        for &(player, object, _, level, masteries) in &winners {
            let level = level.current_level();
            let (exp, sp) = fight_worth(&fight.prey, winners.len(), level, highest_mastery_level(masteries), rates);
            gains.write(ReceiveExperienceEvent { source: None, target: EntityReference(player, *object), exp, sp });
        }
        let Some(tables) = &tables else { continue };
        let ground = fight.stone.place;
        let owners: Vec<_> = winners.iter().map(|&(player, object, ..)| EntityReference(player, *object)).collect();
        let kill = Kill { summoned: false, region: Some(fight.stone.place.region().id()) };
        let normal = EntityRarity::new(false, EntityRarityType::Normal);
        let loot = fight.prey.iter().flat_map(|monster| tables.generate(monster.ref_id(), normal, kill)).collect();
        for (item, owner) in shares(loot, owners.len()) {
            let spot = GlobalLocation(ground.to_location().random_in_radius(SPREAD)).with_y(ground.0.y);
            let origin = copy.anchor.beside(spot, copy.anchor.rotation());
            drops.write(SpawnDrop { fallback_y: spot.0.y, ..SpawnDrop::new(item, &origin, Some(owners[owner])) });
        }
    }
}

/// One heap of gold for everybody, all of the same size, and the other items in turn.
fn shares(loot: Vec<Item>, winners: usize) -> Vec<(Item, usize)> {
    let mut gold = 0_u64;
    let mut heap = None;
    let mut shares = Vec::new();
    for item in loot {
        if let ItemTypeData::Gold { amount } = item.type_data {
            gold += u64::from(amount);
            heap = Some(item);
        } else {
            shares.push((item, shares.len() % winners));
        }
    }
    let amount = u32::try_from(gold / winners as u64).unwrap_or(u32::MAX);
    if let Some(heap) = heap.filter(|_| amount > 0) {
        shares.extend((0..winners).map(|winner| {
            (Item { type_data: ItemTypeData::Gold { amount }, ..heap }, winner)
        }));
    }
    shares
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::loot::fake_gold_item;

    #[test]
    fn gold_is_shared_evenly_and_items_go_around() {
        let reference: &'static _ = Box::leak(Box::new(fake_gold_item(1)));
        let item = |type_data| Item { reference, variance: None, type_data, advanced: 0, magic: [0; 11], sockets: [-1; 3] };
        let gold = |amount| item(ItemTypeData::Gold { amount });
        let thing = || item(ItemTypeData::Consumable { amount: 1 });
        let shared = shares(vec![gold(70), thing(), gold(31), thing(), thing()], 2);
        let owners: Vec<_> = shared.iter().map(|(item, owner)| {
            (matches!(item.type_data, ItemTypeData::Gold { amount: 50 }), *owner)
        }).collect();
        assert_eq!(owners, [(false, 0), (false, 1), (false, 0), (true, 0), (true, 1)]);
        assert!(shares(vec![gold(1)], 2).is_empty());
    }
}
