//! News for everybody in the world: rare finds, boxes, Magic POP and alchemy.
//! Who hears what is a local choice. See docs/systems/announcements.md.
use super::inventory::checkout::Receipt;
use super::{alchemy, magic_pop};
use crate::comp::{drop::Drop, net::Client, player::Player, pos::Position};
use crate::config::GameConfig;
use crate::world::WorldData;
use bevy::prelude::*;
use silkroad_data::{itemdata::{RefItemData, RefItemRarity}, DataEntry};
use silkroad_game_base::{ItemTypeData, SpawningState};
use silkroad_protocol::alchemy::{ReinforceResult, UpgradeResult};
use silkroad_protocol::announcements::{ItemNews, LegendNews, MagicPopWin, ReinforcementNews};

/// Local choice. The client has a text for every level.
const LOWEST_PLUS: u8 = 10;

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub(crate) enum News {
    Item(ItemNews),
    MagicPop(MagicPopWin),
    Reinforcement(ReinforcementNews),
    Legend(LegendNews),
}

pub(super) fn install(app: &mut App) {
    app.add_message::<News>()
        .add_systems(Update, tell.run_if(|settings: Res<GameConfig>| settings.systems.announcements));
}

/// A client on a loading screen or in the character selection hears nothing.
fn tell(mut news: MessageReader<News>, players: Query<(&Client, &Player)>) {
    for news in news.read() {
        for (client, _) in players.iter().filter(|(_, player)| player.character.state == SpawningState::Finished) {
            match news.clone() {
                News::Item(news) => client.send(news),
                News::MagicPop(news) => client.send(news),
                News::Reinforcement(news) => client.send(news),
                News::Legend(news) => client.send(news),
            }
        }
    }
}

fn is_rare(item: &RefItemData) -> bool {
    matches!(item.rarity, RefItemRarity::Seal | RefItemRarity::Roc | RefItemRarity::Legend)
}

/// Only what a monster left to somebody. What a player lays down belongs to nobody, or two
/// friends could announce the same sword all day.
pub(crate) fn found(drop: &Drop, released: bool, player: &str, place: &Position) -> Option<News> {
    let left_by_a_monster = released || drop.owner.is_some() || drop.shared_party.is_some();
    let gear = matches!(drop.item.type_data, ItemTypeData::Equipment { .. });
    (left_by_a_monster && gear && is_rare(drop.item.reference)).then(|| {
        News::Item(ItemNews::Found {
            player: player.to_owned(),
            region: place.position().region().id(),
            item: drop.item.reference.common.ref_id,
        })
    })
}

/// What a stored purchase is worth telling. It comes after the commit.
pub(super) fn of_receipt(receipt: &Receipt, player: &str) -> Option<News> {
    let item = |id| WorldData::items().find_id(id);
    match receipt {
        Receipt::MagicPop(magic_pop::Reply::Play { won: Some(item) }) => {
            Some(News::MagicPop(MagicPopWin { item: *item, amount: 1 }))
        },
        Receipt::Box(reply) => reply.news(player),
        Receipt::Alchemy { reply, .. } => match &**reply {
            alchemy::Reply::Reinforce(ReinforceResult::Finished { success: 1, item: Some(new), .. }) => {
                reinforced(player, item(new.res_id)?, new.equipment.plus_level)
            },
            alchemy::Reply::Upgrade(_, UpgradeResult::Finished { result_id, .. }) if *result_id != 0 => {
                promoted(player, item(*result_id)?)
            },
            _ => None,
        },
        _ => None,
    }
}

fn reinforced(player: &str, item: &RefItemData, plus: u8) -> Option<News> {
    (plus >= LOWEST_PLUS).then(|| {
        News::Reinforcement(ReinforcementNews { player: player.to_owned(), item_code: item.code().to_owned(), plus: plus.into() })
    })
}

fn promoted(player: &str, item: &RefItemData) -> Option<News> {
    (item.rarity == RefItemRarity::Legend)
        .then(|| News::Legend(LegendNews { player: player.to_owned(), item_code: item.code().to_owned() }))
}

/// The client knows three boxes.
pub(super) fn unpacked(kind: u8, item: u32, player: &str) -> Option<News> {
    matches!(kind, 1 | 3 | 4).then(|| News::Item(ItemNews::Unpacked { kind, player: player.to_owned(), item }))
}

#[cfg(test)]
#[path = "announcements_tests.rs"]
mod tests;
