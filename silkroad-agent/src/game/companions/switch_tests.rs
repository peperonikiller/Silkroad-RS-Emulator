//! The scrolls of the client data beside the general item use and the horses.
//! With the switch off no pet request is answered and scrolls are refused.
use super::tests::*;
use super::*;
use crate::agent::component::Agent;
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{exp::SP, Mana};
use crate::event::{DamageReceiveEvent, EntityDeath};
use crate::ext::{ActionIdCounter, Navmesh};
use crate::sync::SynchronizationCollector;
use crate::world::{packed_test_items, WorldData};
use super::commands::Pending;
use crate::persistence::WriteOutcome;
use silkroad_game_base::InventoryChange;
use silkroad_protocol::inventory::ItemUseResponse;
use silkroad_protocol::mounts::{CompanionResponse, COMPANION_FOLLOW, COMPANION_PICKUP};
use silkroad_protocol::movement::PlayerMovementRequest;
use skrillax_server::DetachedPeer;

const MONKEY: u32 = 7489;
const WOLF: u32 = 7488;
/// A number in the variance column that never belonged to a pet.
const STRAY: u64 = 77;

#[derive(Default, Debug, PartialEq)]
struct Answers {
    used: Vec<Option<(u8, u16, [u8; 4])>>,
    dismissed: Vec<bool>,
    commands: Vec<u8>,
    windows: Vec<u32>,
}

fn answers(peer: &DetachedPeer) -> Answers {
    let mut all = Answers::default();
    while let Some(packet) = peer.sent() {
        if let Some(reply) = packet.as_packet::<ItemUseResponse>() {
            all.used.push(match *reply {
                ItemUseResponse::Success { slot, remaining_amount, type_id } => Some((slot, remaining_amount, type_id)),
                ItemUseResponse::Failure { .. } => None,
            });
        } else if let Some(reply) = packet.as_packet::<DismissPetResult>() {
            all.dismissed.push(matches!(reply, DismissPetResult::Success));
        } else if let Some(CompanionResponse::Failure { operation, .. }) = packet.as_packet::<CompanionResponse>() {
            all.commands.push(*operation);
        } else if let Some(info) = packet.as_packet::<RidingInfo>() {
            all.windows.push(info.vehicle);
        }
    }
    all
}

fn scroll(id: u32) -> Item {
    let reference = packed_test_items().find_id(id).unwrap();
    Item { reference, variance: None, ..item(1, reference.common.type_id, 1) }
}

/// A player with an unused Monkey and Wolf scroll in 17 and 18. The first has a stray variance.
fn all_systems(companions: bool) -> (Game, Entity, DetachedPeer) {
    let mut game = Game::bare();
    let mut config = GameConfig { max_level: 100, ..GameConfig::default() };
    config.systems.companions = companions;
    game.app
        .insert_resource(config)
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .init_resource::<ActionIdCounter>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<crate::game::inventory::checkout::Pending>()
        .init_resource::<Time<Real>>()
        .add_message::<DamageReceiveEvent>()
        .add_message::<EntityDeath>()
        .add_message::<PlayerInputEvent<PlayerMovementRequest>>();
    install(&mut game.app);
    #[cfg(feature = "riding-horses")]
    crate::game::mounts::install(&mut game.app);
    game.app.add_systems(Update, crate::game::inventory::handle_item_use_input);
    let (owner, peer) = game.join(1, &[(17, Item { variance: Some(STRAY), ..scroll(MONKEY) }), (18, scroll(WOLF))]);
    game.app.world_mut().entity_mut(owner).insert((
        PetKeeper::new([]),
        (Mana::with_max(100), ActiveStatusEffects::default(), Agent::default(), SP::new(0)),
        (crate::comp::player::Buffed::default(), GoalTracker::default(), AgentStateQueue::default()),
    ));
    (game, owner, peer)
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn one_system_answers_for_the_scrolls_of_the_client_data() {
    let media =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    for companions in [false, true] {
        let (mut game, owner, peer) = all_systems(companions);
        let mut shown = Vec::new();
        if companions {
            // Flags are metadata, but the subtype must still match the scroll.
            game.send(owner, ItemUseRequest { slot: 17, type_id: [0x31, 8, 1, 1], extra: vec![] });
            assert_eq!(answers(&peer).used, [None]);
            assert!(game.app.world().resource::<Pending>().0.is_empty());
        }
        // The official client copies item flags into the low nibble. Summon
        // the wolf first, then the cash pickup scroll while it is out.
        for (slot, type_id) in [(18, [0x30, 8, 1, 1]), (17, [0x31, 8, 1, 2])] {
            game.send(owner, ItemUseRequest { slot, type_id, extra: vec![] });
            if !companions {
                assert_eq!(answers(&peer), Answers { used: vec![None], ..Answers::default() });
                continue;
            }
            // There is no database here, so the test says that the pet is stored.
            let (answer, result) = tokio::sync::oneshot::channel();
            let mut pending = game.app.world_mut().resource_mut::<Pending>();
            let id = pending.0[0].pet.id;
            assert!(id != STRAY && pending.0[0].pet.bag.items().next().is_none());
            let new = |change: &InventoryChange| matches!(change, InventoryChange::AddItem { item, .. } if item.variance == Some(id));
            assert!(pending.0[0].bag.len() == 1 && new(&pending.0[0].bag[0]));
            pending.0[0].result = super::commands::Ticket::Bag(result);
            answer.send(WriteOutcome::Stored).unwrap();
            game.app.update();
            game.app.update();
            let all = answers(&peer);
            assert_eq!(all.used, [Some((slot, 1, type_id))]);
            assert_eq!(all.windows.len(), 1, "slot {slot}");
            shown.extend(all.windows);
        }
        let wolf = shown.first().copied().unwrap_or(3_000_000);
        for (operation, payload) in [(COMPANION_ATTACK, vec![1, 0, 0, 0]), (COMPANION_PICKUP, vec![1, 0, 0, 0])] {
            game.send(owner, CompanionRequest { vehicle: wolf, operation, payload });
            assert_eq!(answers(&peer).commands, if companions { vec![operation] } else { vec![] });
        }
        game.send(owner, CompanionRequest { vehicle: wolf, operation: COMPANION_FOLLOW, payload: vec![] });
        assert!(answers(&peer).commands.is_empty());
        for uid in shown.iter().copied().chain([4_000_000]) {
            game.send(owner, DismissPet { unique_id: uid });
            assert_eq!(answers(&peer).dismissed, if companions { vec![uid != 4_000_000] } else { vec![] });
        }
    }
}
