//! The bar while the crystals of quest 357 look for the relic.
use super::*;
use crate::game::quest::feats::BUSY;
use silkroad_protocol::inventory::ItemUseResponse;
use skrillax_server::DetachedPeer;

const QUEST: u32 = 357;
const CRYSTAL: u32 = 23342;

#[derive(Debug, PartialEq)]
enum Seen {
    Started(u32, u8),
    Stopped(u32),
    Refused,
    Used(u16),
    Failed(u16),
}
use Seen::*;

fn seen(peer: &DetachedPeer) -> Vec<Seen> {
    std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| {
            if let Some(GatheringStarted { quest, seconds }) = packet.as_packet() {
                return Some(Started(*quest, *seconds));
            }
            if let Some(answer) = packet.as_packet::<GatheringStopped>() {
                return Some(match answer {
                    GatheringStopped::Stopped { quest } => Stopped(*quest),
                    GatheringStopped::Refused { .. } => Refused,
                });
            }
            packet.as_packet::<ItemUseResponse>().map(|answer| match answer {
                ItemUseResponse::Success { remaining_amount, .. } => Used(*remaining_amount),
                ItemUseResponse::Failure { error_code } => Failed(*error_code),
            })
        })
        .collect()
}

impl Game {
    /// A player with three crystals between the pagodas, with a bar of three seconds.
    fn digger() -> (Self, DetachedPeer) {
        let mut game = start(QUEST);
        game.app.insert_resource(Pace::for_test(3));
        for _ in 0..3 {
            game.kill(2111);
        }
        assert_eq!(game.has(CRYSTAL), 3);
        game.stand((157, 101), 700., 1300.);
        let peer = game.listen();
        (game, peer)
    }

    fn listen(&mut self) -> DetachedPeer {
        let (client, peer) = skrillax_server::Connection::detached();
        self.app.world_mut().entity_mut(self.player).insert(Client(client));
        peer
    }

    fn pass(&mut self, seconds: u64) {
        self.wait(seconds);
        self.app.update();
    }

    fn gathers(&self) -> bool {
        self.app.world().get::<Gathering>(self.player).is_some()
    }
}

#[test]
fn the_crystal_is_used_up_when_the_bar_is_full() {
    let (mut game, peer) = Game::digger();
    assert!(!game.use_up(CRYSTAL), "nothing is stored yet");
    assert_eq!(seen(&peer), [Used(3), Started(QUEST, 3)]);
    // A second click while it runs.
    assert!(!game.use_up_at_once(CRYSTAL));
    assert_eq!(seen(&peer), [Failed(BUSY)]);
    game.pass(2);
    assert!(game.gathers() && game.open_writes() == 0);
    game.pass(1);
    assert!(!game.gathers());
    assert_eq!(game.open_writes(), 1);
    game.answer(false);
    assert_eq!(game.has(CRYSTAL), 2);
    game.pass(10);
    assert_eq!(game.open_writes(), 0, "it works once");
    assert!(seen(&peer).is_empty(), "the client has had its answer");
}

#[test]
fn replacing_the_crystal_with_another_active_quest_tool_does_not_use_it() {
    let (mut game, peer) = Game::digger();
    game.use_up(CRYSTAL);
    assert_eq!(seen(&peer), [Used(3), Started(QUEST, 3)]);
    let player = game.player;
    let raw = *game.stored.bag.iter().find(|(_, held)| held.0 == CRYSTAL).unwrap().0;
    let world = game.app.world_mut();
    let bell = quest_item(23329, 1).unwrap();
    assert_eq!(bell.reference.common.type_id.to_packed_le_bytes(),
        quest_item(CRYSTAL, 1).unwrap().reference.common.type_id.to_packed_le_bytes());
    world.get_mut::<QuestJournal>(player).unwrap().quests.insert(349, StoredQuest::new(349, QuestState::Hunting));
    {
        let mut bag = world.get_mut::<PlayerInventory>(player).unwrap();
        let slot = bag.slot_from_raw(raw).unwrap();
        bag.take_from_slot(slot, 3).unwrap();
        bag.put_item_at(slot, bell).unwrap();
        bag.take_final_slots();
    }
    game.pass(3);
    assert!(!game.gathers());
    assert_eq!(game.open_writes(), 0);
    assert!(game.drain::<SpawnMonster>().is_empty());
    assert!(seen(&peer).is_empty(), "no reply or notice for a bell the player never used");
    let bag = game.app.world().get::<PlayerInventory>(player).unwrap();
    assert_eq!(bag.get_item_at(bag.slot_from_raw(raw).unwrap()).unwrap().reference.common.ref_id, 23329);
}

#[test]
fn a_bar_for_the_other_crystal_quest_cannot_finish_this_quest() {
    let (mut game, peer) = Game::digger();
    let slot = *game.stored.bag.iter().find(|(_, held)| held.0 == CRYSTAL).unwrap().0;
    let type_id = quest_item(CRYSTAL, 1).unwrap().reference.common.type_id.to_packed_le_bytes();
    game.app.world_mut().write_message(Gathered {
        quest: 371,
        item: CRYSTAL,
        request: PlayerInputEvent { player: game.player, input: ItemUseRequest { slot, type_id, extra: vec![] } },
    });
    game.app.update();
    assert_eq!(game.open_writes(), 0);
    assert_eq!(game.has(CRYSTAL), 3);
    assert_eq!(seen(&peer), [Failed(feats::INVALID_ITEM)]);
}

#[test]
fn a_cancel_queued_before_loading_cannot_close_a_bar_on_the_loading_screen() {
    let (mut game, peer) = Game::digger();
    game.use_up(CRYSTAL);
    assert_eq!(seen(&peer), [Used(3), Started(QUEST, 3)]);
    game.app.world_mut().get_mut::<Player>(game.player).unwrap().character.state = SpawningState::Loading;
    game.send(CancelGathering { quest: QUEST });
    assert!(!game.gathers());
    assert!(seen(&peer).is_empty());
    game.pass(5);
    assert_eq!((game.open_writes(), game.has(CRYSTAL)), (0, 3));
}

#[test]
fn the_button_stops_it_and_the_crystal_stays() {
    let (mut game, peer) = Game::digger();
    game.send(CancelGathering { quest: QUEST });
    assert_eq!(seen(&peer), [Refused], "nothing runs");
    game.use_up(CRYSTAL);
    seen(&peer);
    game.send(CancelGathering { quest: 1 });
    assert!(game.gathers());
    let player = game.player;
    for _ in 0..2 {
        game.app.world_mut().write_message(PlayerInputEvent { player, input: CancelGathering { quest: QUEST } });
    }
    game.app.update();
    assert_eq!(seen(&peer), [Refused, Stopped(QUEST), Refused]);
    game.pass(10);
    assert_eq!((game.open_writes(), game.has(CRYSTAL)), (0, 3));
    // It can begin again.
    game.use_up(CRYSTAL);
    assert!(game.gathers());
}

/// The client stops the program if it has to close a bar that has run out.
#[test]
fn nothing_closes_the_bar_in_its_last_second() {
    let (mut game, peer) = Game::digger();
    game.use_up(CRYSTAL);
    seen(&peer);
    game.pass(2);
    game.send(CancelGathering { quest: QUEST });
    assert_eq!(seen(&peer), [Refused]);
    game.stand((157, 101), 800., 1300.);
    game.app.update();
    assert!(!game.gathers() && seen(&peer).is_empty(), "walking away still ends it");
    game.pass(1);
    assert_eq!((game.open_writes(), game.has(CRYSTAL)), (0, 3));
}

#[test]
fn whoever_leaves_dies_or_gives_up_finds_nothing() {
    for (case, told) in [("walks", true), ("dies", true), ("gives up", true), ("loads", false), ("logs out", false)] {
        let (mut game, peer) = Game::digger();
        game.use_up(CRYSTAL);
        seen(&peer);
        let player = game.player;
        match case {
            "walks" => game.stand((157, 101), 710., 1300.),
            "dies" => game.app.world_mut().get_mut::<Health>(player).unwrap().current_health = 0,
            "gives up" => { game.app.world_mut().get_mut::<QuestJournal>(player).unwrap().quests.remove(&QUEST); },
            "loads" => game.app.world_mut().get_mut::<Player>(player).unwrap().character.state = SpawningState::Loading,
            _ => game.relog(),
        }
        game.app.update();
        assert!(!game.gathers(), "{case}");
        assert_eq!(seen(&peer), if told { vec![Stopped(QUEST)] } else { vec![] }, "{case}");
        game.pass(10);
        assert_eq!((game.open_writes(), game.has(CRYSTAL)), (0, 3), "{case}");
    }
}

#[test]
fn being_hit_does_not_matter() {
    let (mut game, _peer) = Game::digger();
    game.use_up(CRYSTAL);
    game.app.world_mut().get_mut::<Health>(game.player).unwrap().reduce(50);
    game.pass(3);
    assert_eq!(game.open_writes(), 1);
}

#[test]
fn only_the_items_that_gather_have_a_bar() {
    use feats::Usage::{self, *};
    let slow: Vec<_> = feats::FEATS.iter().filter(|feat| feat.usage.as_ref().is_some_and(Usage::gathers)).collect();
    let quests: std::collections::BTreeSet<_> = slow.iter().map(|feat| feat.quest).collect();
    assert_eq!(quests, [140, 286, 357, 371].into());
    for feat in slow {
        let usage = feat.usage.as_ref().unwrap();
        assert!(matches!(usage, Dig { .. } | Gather { .. } | Mine { .. }));
        assert!(usage.pause() >= Duration::from_secs(5), "the bar is never longer than the pause");
    }
}
