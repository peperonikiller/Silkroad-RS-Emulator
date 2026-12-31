//! Native v1.696 wire fixture for the isolated recovery server. Requires an
//! Agent reservation and a disposable character seeded by the staging script.
use pk2_sync::sync::readonly::Pk2;
use silkroad_data::{characterdata::load_character_map, itemdata::load_item_map};
use silkroad_data::npc_pos::NpcPosition;
use silkroad_data::teleport::{load_fortress_gates, load_teleport_buildings, load_teleport_map};
use silkroad_definitions::rarity::EntityRarity;
use silkroad_definitions::type_id::{ObjectItem, ObjectType};
use silkroad_protocol::auth::{AuthRequest, AuthResponse, AuthResult};
use silkroad_protocol::attendance::{AttendanceRequest, AttendanceResponse};
use silkroad_protocol::character::{
    CharacterJoinRequest, CharacterJoinResponse, CharacterJoinResult, FinishLoading, MacroRequest, MacroResponse, MacroStatus,
};
use silkroad_protocol::chat::{ChatMessage, ChatMessageResponse, ChatMessageResult, ChatSource, ChatTarget, ChatUpdate};
use silkroad_protocol::consignment::*;
use silkroad_protocol::inventory::{ConsignmentItem, ConsignmentList, ConsignmentResponse, ConsignmentResult};
use silkroad_protocol::combat::{ActionTarget, DoActionResponseCode, DoActionType, PerformAction, PerformActionResponse, PerformActionUpdate, ReceiveExperience};
use silkroad_protocol::gm::{GmCommand, GmResponse, GmResponseResult};
use silkroad_protocol::inventory::{
    AdditionalMove, InventoryOperation, InventoryOperationError, InventoryOperationRequest, InventoryOperationResponseData,
    InventoryOperationResult, ItemUseRequest, ItemUseResponse,
};
use silkroad_protocol::movement::{EntityMovementInterrupt, EntityMovementState, MovementDestination, PlayerMovementResponse};
use silkroad_protocol::party::{LootAmount, PartyLoot, InvitationAnswer, PartyCreateRequest, PartyCreateResponse, PartyInviteRequest, PartyInviteResponse, PartyInvitation, PartyJoinResponse, PartyKickRequest, PartyLeaveRequest, PartyMatchingList, PartyMatchingListRequest, PartyMatchingPublish, PartyMatchingPublished, PartyMatchingEdit, PartyMatchingEdited, PartyMatchingDelete, PartyMatchingDeleted, PartyMatchingForm, PartyMatchingSettings, PartyMatchingFormResult, PartySnapshot, PartyUpdate};
use silkroad_protocol::party::{PartyMatchingAnswer, PartyMatchingApply, PartyMatchingInspect, PartyMatchingMembers, PartyMatchingPrompt, PartyMatchingResult};
use silkroad_protocol::quest::{
    AbandonQuest, AbandonQuestResult, QuestDialogue, QuestDialogueSelection, QuestMapMarker, QuestNotice, QuestProgress, QuestProgressUpdate, RemoveQuestMarker,
};
use silkroad_protocol::spawn::{
    register_ref_id, register_teleport_gate_refs, CharacterSpawn, CharacterSpawnEnd, CharacterSpawnStart, EntityTypeSpawnData, GroupEntitySpawnData,
    GroupEntitySpawnEnd, GroupEntitySpawnStart, GroupSpawnDataContent, GroupSpawnType,
};
use silkroad_protocol::world::{
    AliveState, CelestialUpdate, CharacterFinished, CharacterPointsUpdate, EntityUpdateState, GateTravel, GateTravelResult, GateTravelTarget, NpcTalkRequest, NpcTalkResponse, RebirthRequest, SetReturnPoint, SetReturnPointResult, SingleBuffRemoved, TimedItemBuffAdded,
    TargetEntity, TargetEntityResponse, TargetEntityResult, UpdatedState, UnTargetEntityResponse, WorldReset, WorldResetReady,
};
use silkroad_protocol::IdentityInformation;
use silkroad_protocol::KeepAlive;
use silkroad_protocol::movement::{MovementTarget, PlayerMovementRequest};
use silkroad_protocol::world::{CharacterEquipmentRemove, CharacterEquipmentUpdate};
use silkroad_protocol::world::{CancelReturn, CancelReturnResult};
use skrillax_packet::Packet;
use skrillax_stream::handshake::{HandshakePacketRegistryExt, PassiveSecuritySetup};
use skrillax_stream::registry::PacketRegistry;
use skrillax_stream::stream::{InStreamError, SilkroadStreamRead, SilkroadStreamWrite, SilkroadTcpExt};
use std::time::{Duration, Instant};
use tokio::net::{tcp::{OwnedReadHalf, OwnedWriteHalf}, TcpStream};
use tokio::time::timeout;

type Reader = SilkroadStreamRead<OwnedReadHalf>;
type Writer = SilkroadStreamWrite<OwnedWriteHalf>;

fn verify_level_tokens(
    items: &'static silkroad_data::DataMap<silkroad_data::itemdata::RefItemData>,
    monsters: &'static silkroad_data::DataMap<silkroad_data::characterdata::RefCharacterData>,
    gold: &'static silkroad_data::gold::GoldMap,
) {
    use silkroad_loot::{LootRandom, LootTables};
    struct EveryRoll;
    impl LootRandom for EveryRoll {
        fn below(&mut self, _: u64) -> u64 { 0 }
        fn probability(&mut self, _: f64) -> bool { true }
        fn range(&mut self, min: u32, _: u32) -> u32 { min }
    }
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../configs/loot");
    let tables = LootTables::load_and_compile(&directory, 1.0, items, monsters, gold).unwrap();
    for (level, tokens) in [
        (1, &[38989][..]), (20, &[38989]), (21, &[38989, 38990]),
        (23, &[38989, 38990]), (24, &[38990]), (40, &[38990]),
        (41, &[38990, 38991]), (43, &[38990, 38991]), (44, &[38991]),
        (69, &[38991]), (70, &[38991]),
    ] {
        let monster = monsters.iter().find(|entry| {
            entry.level == level && entry.common.service && tables.has_plan(entry.common.ref_id)
        }).unwrap_or_else(|| panic!("missing active target monster for level {level}"));
        let actual: Vec<_> = tables.generate(monster.common.ref_id, monster.rarity, &mut EveryRoll)
            .into_iter().map(|item| item.reference.common.ref_id).filter(|id| (38989..=38991).contains(id)).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        assert_eq!(&actual, tokens, "wrong token drop for level {level}");
    }
    println!("PASS target loot catalogue and token band boundaries through level 70");
}

async fn verify_macro(scenario: &str, reader: &mut Reader, writer: &mut Writer) -> Result<(), Box<dyn std::error::Error>> {
    let MacroStatus::Possible(mask, sections) = receive::<MacroStatus>(reader).await else {
        panic!("expected native macro configuration");
    };
    assert_eq!(mask, 7);
    writer.write_packet(FinishLoading).await?;
    receive::<CharacterFinished>(reader).await;
    let mut potion = vec![3, 0, 0];
    potion.extend(0..72);
    // CnCombat learns Wolf Bite Spear at rank 9 (708). Retain the sparse slot through reconnect.
    let skill = vec![2, 0, 0, 9, 2, 5, 0, 7, 0xc4, 0x02, 0, 0, 3, 12, 5, 1, 0, 0];
    let hunt = vec![2, 0, 1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
    let packets = [potion, skill, hunt];
    if scenario == "macro-relog" {
        assert_eq!(sections.len(), 3);
        for (section, input) in packets.iter().enumerate() {
            let expected = silkroad_protocol::macro_settings::MacroSection::merge_update(section as u8, input, None).unwrap();
            assert_eq!(sections[section], expected);
        }
        println!("PASS 3555 restores potion, skill and hunt settings after a new Agent process");
        return Ok(());
    }
    assert!(sections.is_empty());
    for (section, payload) in packets.into_iter().enumerate() {
        let section = section as u8;
        writer.write_packet(MacroRequest::SaveConfig { section, config_bytes: payload }).await?;
        assert_eq!(receive::<MacroResponse>(reader).await, MacroResponse::SaveConfig { section, result: 1 });
    }
    writer.write_packet(MacroRequest::SaveConfig { section: 2, config_bytes: vec![2, 0, 1] }).await?;
    let response = receive::<MacroResponse>(reader).await;
    assert!(matches!(response, MacroResponse::SaveConfig { section: 2, result } if result != 1));
    println!("PASS 7554/B554 stores all sections and rejects a truncated update");
    Ok(())
}

async fn receive<T: Packet + 'static>(reader: &mut Reader) -> T {
    receive_for(reader, Duration::from_secs(10)).await
}

async fn receive_for<T: Packet + 'static>(reader: &mut Reader, limit: Duration) -> T {
    timeout(limit, async {
        loop {
            match reader.next_packet().await {
                Ok(packet) if packet.opcode() == T::ID => return packet.into_packet::<T>().unwrap(),
                Ok(_) | Err(InStreamError::UnmatchedOpcode(_)) => {},
                Err(error) => panic!("reading {:04x}: {error}", T::ID),
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timeout reading {:04x}", T::ID))
}

async fn assert_silent(reader: &mut Reader, opcodes: &[u16]) {
    let result = timeout(Duration::from_millis(500), async {
        loop {
            match reader.next_packet().await {
                Ok(packet) => assert!(
                    !opcodes.contains(&packet.opcode()),
                    "unexpected packet {:04x}",
                    packet.opcode()
                ),
                Err(InStreamError::UnmatchedOpcode(opcode)) => {
                    assert!(
                        !opcodes.contains(&opcode),
                        "unexpected unregistered packet {opcode:04x}"
                    );
                },
                Err(error) => panic!("unexpected connection error: {error}"),
            }
        }
    })
    .await;
    assert!(result.is_err());
}

/// Steps of the natural recovery that fit into this time: one every 4 seconds,
/// none for the dead.
fn rest_steps(spawn: &CharacterSpawn, since: Instant) -> u32 {
    if spawn.hp == 0 { 0 } else { (since.elapsed().as_secs() / 4) as u32 }
}

/// Nothing but the natural recovery may change HP and MP. Both rise together by
/// 1, which is 0.5% of the 200 that a character of level 1 has.
fn assert_only_rest(spawn: &CharacterSpawn, after: &CharacterSpawn, since: Instant) {
    let possible: Vec<_> = (0..=rest_steps(spawn, since))
        .map(|steps| ((spawn.hp + steps).min(200), (spawn.mp + steps).min(200)))
        .collect();
    assert!(possible.contains(&(after.hp, after.mp)), "{}/{} is not in {possible:?}", after.hp, after.mp);
}

async fn receive_spawn(reader: &mut Reader) -> CharacterSpawn {
    receive::<CharacterSpawnStart>(reader).await;
    let spawn = receive::<CharacterSpawn>(reader).await;
    receive::<CharacterSpawnEnd>(reader).await;
    // The client builds its windows with the id from 3020, before we hear 34C6.
    let next = timeout(Duration::from_secs(20), reader.next_packet()).await.expect("nothing behind 34A6");
    let own = next.expect("3020 has to follow 34A6").into_packet::<CelestialUpdate>().expect("3020 has to follow 34A6");
    assert_eq!(own.unique_id, spawn.unique_id);
    spawn
}

/// Follows the official client: the own list behind the loading screen, the
/// menu of the market NPC, its window, and requests while the NPC stays selected.
async fn verify_market(relog: bool, reader: &mut Reader, writer: &mut Writer) -> Result<(), Box<dyn std::error::Error>> {
    const JUEL: u32 = 33343;
    const POTION: u32 = 4;
    writer.write_packet(FinishLoading).await?;
    writer.write_packet(ConsignmentList).await?;
    let (mut own, mut npc) = (None::<Vec<ConsignmentItem>>, None);
    let mut shown = 0;
    timeout(Duration::from_secs(20), async {
        while own.is_none() || npc.is_none() {
            let packet = match reader.next_packet().await {
                Ok(packet) => packet,
                Err(InStreamError::UnmatchedOpcode(_)) => continue,
                Err(error) => panic!("waiting for the market: {error}"),
            };
            match packet.opcode() {
                // The client's own sum for a price below one million.
                ConsignmentRates::ID => shown = 1000 * u64::from(packet.into_packet::<ConsignmentRates>().unwrap().deposit[0]) / 100,
                ConsignmentResponse::ID => match packet.into_packet::<ConsignmentResponse>().unwrap().result {
                    ConsignmentResult::Success { items } => own = Some(items),
                    refused => panic!("own list refused: {refused:?}"),
                },
                GroupEntitySpawnData::ID => {
                    npc = npc.or(packet.into_packet::<GroupEntitySpawnData>().unwrap().content.iter().find_map(|entry| match entry {
                        GroupSpawnDataContent::Spawn { data: EntityTypeSpawnData::NPC { ref_id: JUEL, unique_id, .. } } => {
                            Some(*unique_id)
                        },
                        _ => None,
                    }));
                },
                _ => {},
            }
        }
    })
    .await?;
    let (own, unique_id) = (own.unwrap(), npc.unwrap());
    println!("PASS 750E right behind 34C6 is answered with {} own listings", own.len());

    writer.write_packet(TargetEntity { unique_id }).await?;
    let TargetEntityResult::Success(target) = receive::<TargetEntityResponse>(reader).await.result else {
        panic!("market NPC rejected")
    };
    assert_eq!(target.standard_npc_menu().unwrap().option_mask, 5 | 1 << NPC_MENU_BIT_MARKET);
    writer.write_packet(NpcTalkRequest { unique_id, option: NPC_MENU_BIT_MARKET }).await?;
    assert!(matches!(receive::<NpcTalkResponse>(reader).await, NpcTalkResponse::Success { option: NPC_MENU_BIT_MARKET }));
    println!("PASS B045 shows menu bit 0x21 and 7046 with option 0x21 opens the window");

    if relog {
        assert_eq!(own.len(), 1);
        assert_eq!((own[0].ref_item_id, own[0].sell_count, own[0].price, own[0].status), (POTION, 18, 1000, state::SELLING));
        writer.write_packet(ConsignmentCancel::One { listing: own[0].personal_id }).await?;
        let ConsignmentCancelResponse::Success { rows } = receive(reader).await else { panic!("take back refused") };
        assert_eq!((rows.len(), rows[0].item.content.res_id), (1, POTION));
        println!("PASS the listing survived the new login and came back");
    } else {
        assert!(own.is_empty());
        let offer = ConsignmentOffer { bag_slot: 17, amount: 18, reference: POTION, category: 0, price: 1000 };
        writer.write_packet(ConsignmentRegister { offers: vec![offer] }).await?;
        let ConsignmentRegisterResponse::Success { rows } = receive(reader).await else { panic!("registration refused") };
        assert_eq!((rows.len(), rows[0].bag_slot, rows[0].deposit, shown), (1, 17, 10, 10));
        println!("PASS an item is registered while the NPC is selected");
    }
    let search = ConsignmentSearch { mode: 1, page: 0, category: 1, degree: 0, text: String::new() };
    writer.write_packet(search).await?;
    assert!(matches!(receive::<ConsignmentSearchResponse>(reader).await, ConsignmentSearchResponse::Success { .. }));
    writer.write_packet(ConsignmentClose).await?;
    assert_eq!(receive::<ConsignmentCloseResponse>(reader).await, ConsignmentCloseResponse::Success);
    println!("PASS search and close");
    Ok(())
}

async fn verify_proximity(
    scenario: &str,
    name: &str,
    reader: &mut Reader,
    writer: &mut Writer,
) -> Result<u32, Box<dyn std::error::Error>> {
    let holding = scenario.ends_with("-hold");
    let expected_region = std::env::var("SR_RECOVERY_REGION")?.parse::<u16>()?;
    let (peer, model, expected_gear) = if holding {
        ("NearSword", 14721, &[(10730, Some(2))][..])
    } else {
        ("NearBow", 1907, &[(62, None), (3636, Some(3))][..])
    };
    writer.write_packet(FinishLoading).await?;
    let mut finished = false;
    let mut peer_uid = None;
    timeout(Duration::from_secs(25), async {
        while !finished || peer_uid.is_none() {
            let packet = match reader.next_packet().await {
                Ok(packet) => packet,
                Err(InStreamError::UnmatchedOpcode(_)) => continue,
                Err(error) => panic!("reading proximity traffic: {error}"),
            };
            match packet.opcode() {
                CharacterFinished::ID => {
                    packet.into_packet::<CharacterFinished>().unwrap();
                    finished = true;
                    if holding {
                        println!("Holding proximity character");
                    }
                },
                GroupEntitySpawnStart::ID => {
                    let start = packet.into_packet::<GroupEntitySpawnStart>().unwrap();
                    let group = receive::<GroupEntitySpawnData>(reader).await;
                    assert_eq!(group.content.len(), usize::from(start.amount));
                    receive::<GroupEntitySpawnEnd>(reader).await;
                    for entry in group.content {
                        let GroupSpawnDataContent::Spawn {
                            data: EntityTypeSpawnData::Character { ref_id, unique_id, position, name, equipment, avatar_items, .. },
                        } = entry else { continue };
                        assert_eq!(start.kind, GroupSpawnType::Spawn);
                        assert_eq!((name.as_str(), ref_id, position.region), (peer, model, expected_region));
                        assert_ne!(unique_id, 0);
                        let mut actual_gear: Vec<_> = equipment.iter().map(|item| (item.item_id, item.upgrade_level)).collect();
                        actual_gear.sort_unstable();
                        assert_eq!(actual_gear, expected_gear);
                        // The hat is no equipment, the client reads it from the list of the avatar window.
                        let clothes: Vec<_> = avatar_items.iter().map(|item| item.item_id).collect();
                        let expected: &[u32] = if scenario == "proximity-join" { &[AVATAR_HAT] } else { &[] };
                        assert_eq!(clothes, expected);
                        peer_uid = Some(unique_id);
                    }
                },
                _ => {},
            }
        }
    }).await?;
    println!("PASS {name} decoded {peer} and equipped item bytes through 3018");
    let peer_uid = peer_uid.unwrap();
    match scenario {
        "proximity-hold" => dress_up(reader, writer).await?,
        "proximity-join" => watch_dressing(peer_uid, reader).await,
        _ => {},
    }
    if scenario == "proximity-hold" {
        timeout(Duration::from_secs(15), async {
            loop {
                let start = receive::<GroupEntitySpawnStart>(reader).await;
                let group = receive::<GroupEntitySpawnData>(reader).await;
                receive::<GroupEntitySpawnEnd>(reader).await;
                if start.kind == GroupSpawnType::Despawn
                    && group.content.iter().any(|item| matches!(item, GroupSpawnDataContent::Despawn { id } if *id == peer_uid))
                {
                    break;
                }
            }
        }).await?;
        println!("PASS {name} received {peer}'s matching despawn UID");
    }
    Ok(peer_uid)
}

// Seeded for NearBow by the proximity fixture. The hat is worn from the start.
const AVATAR_HAT: u32 = 23289;
const AVATAR_DRESS: u32 = 23293;
const AVATAR_ATTACHMENT: u32 = 24154;
const AVATAR_FLAG: u32 = 10144;

async fn avatar_request(
    reader: &mut Reader, writer: &mut Writer, request: InventoryOperationRequest,
) -> Result<InventoryOperationResult, Box<dyn std::error::Error>> {
    writer.write_packet(InventoryOperation { data: request }).await?;
    Ok(receive::<InventoryOperationResult>(reader).await)
}

/// Bag cells: 17 dress, 18 attachment, 19 flag, 20 hat for women.
async fn dress_up(reader: &mut Reader, writer: &mut Writer) -> Result<(), Box<dyn std::error::Error>> {
    use InventoryOperationError::{DifferentSex, EquipItemErr};
    use InventoryOperationRequest::{EquipAvatar, UnequipAvatar};
    use InventoryOperationResult::{Failure, Success};
    let refused = avatar_request(reader, writer, EquipAvatar { bag: 18, avatar: 1 }).await?;
    assert!(matches!(refused, Failure(EquipItemErr)), "an attachment needs a dress: {refused:?}");
    let refused = avatar_request(reader, writer, EquipAvatar { bag: 20, avatar: 1 }).await?;
    assert!(matches!(refused, Failure(DifferentSex)), "{refused:?}");
    // The same click twice at once. Cell 1 is the first empty one.
    for _ in 0..2 {
        writer.write_packet(InventoryOperation { data: EquipAvatar { bag: 17, avatar: 1 } }).await?;
    }
    let answers = [receive::<InventoryOperationResult>(reader).await, receive::<InventoryOperationResult>(reader).await];
    let accepted = answers.iter().filter(|answer| matches!(answer,
        Success(InventoryOperationResponseData::EquipAvatar { bag: 17, avatar: 1, amount: 1, .. }))).count();
    let failed = answers.iter().filter(|answer| matches!(answer, Failure(_))).count();
    assert_eq!((accepted, failed), (1, 1), "{answers:?}");
    for (bag, asked, cell) in [(18, 2, 2), (19, 3, 3)] {
        let reply = avatar_request(reader, writer, EquipAvatar { bag, avatar: asked }).await?;
        assert!(matches!(&reply, Success(InventoryOperationResponseData::EquipAvatar { bag: from, avatar, amount: 1, additional })
            if (*from, *avatar) == (bag, cell) && additional.is_empty()), "{reply:?}");
    }
    let reply = avatar_request(reader, writer, UnequipAvatar { avatar: 1, bag: 21 }).await?;
    assert!(matches!(&reply, Success(InventoryOperationResponseData::UnequipAvatar { avatar: 1, bag: 21, amount: 1, additional })
        if additional[..] == [AdditionalMove::UnequipAvatar { avatar: 2, bag: 17, amount: 1 }]), "{reply:?}");
    println!("PASS NearBow dressed, was refused and undressed through 7034 and B034");
    Ok(())
}

async fn watch_dressing(peer: u32, reader: &mut Reader) {
    let mut seen = Vec::new();
    let all = timeout(Duration::from_secs(12), async {
        while seen.len() < 5 {
            let packet = match reader.next_packet().await {
                Ok(packet) => packet,
                Err(InStreamError::UnmatchedOpcode(_)) => continue,
                Err(error) => panic!("reading clothes of a peer: {error}"),
            };
            match packet.opcode() {
                CharacterEquipmentUpdate::ID => {
                    let put_on = packet.into_packet::<CharacterEquipmentUpdate>().unwrap();
                    assert_eq!(put_on.entity, peer);
                    seen.push((true, put_on.item_id));
                },
                CharacterEquipmentRemove::ID => {
                    let taken_off = packet.into_packet::<CharacterEquipmentRemove>().unwrap();
                    assert_eq!(taken_off.entity, peer);
                    seen.push((false, taken_off.item_id));
                },
                _ => {},
            }
        }
    }).await;
    assert!(all.is_ok(), "only saw {seen:?}");
    assert_eq!(seen, [
        (true, AVATAR_DRESS), (true, AVATAR_ATTACHMENT), (true, AVATAR_FLAG),
        (false, AVATAR_DRESS), (false, AVATAR_ATTACHMENT),
    ]);
    println!("PASS NearSword saw every piece put on and taken off through 3038 and 3039");
}

async fn check_party_snapshot(reader: &mut Reader, own: u32, leader: u32, sword: u32) {
    let expected_region = std::env::var("SR_RECOVERY_REGION").unwrap().parse::<u16>().unwrap();
    assert!(matches!(receive::<PartyJoinResponse>(reader).await,
        PartyJoinResponse::Success { own_uid } if own_uid == own));
    let party = receive::<PartySnapshot>(reader).await;
    assert_eq!((party.mask, party.leader_uid, party.settings), (3, leader, 4));
    assert_ne!(party.id, 0);
    assert_eq!(party.members.iter().map(|member| (member.uid, member.name.as_str(), member.model))
        .collect::<Vec<_>>(), [(leader, "NearBow", 1907), (sword, "NearSword", 14721)]);
    for member in &party.members {
        assert_eq!(member.position.world_layer, 0x0001_0001);
        let level = if member.name == "NearBow" { 5 } else { 1 };
        assert_eq!((member.mask, member.level, member.position.region, member.status), (0xff, level, expected_region, Some(4)));
    }
}

async fn check_party_removal(reader: &mut Reader, sword: u32, expected: u8) {
    loop {
        match receive::<PartyUpdate>(reader).await {
            PartyUpdate::Remove { uid, reason } => { assert_eq!((uid, reason), (sword, expected)); break; },
            PartyUpdate::Refresh { .. } => {},
            other => panic!("expected party removal, received {other:?}"),
        }
    }
    assert!(matches!(receive::<PartyUpdate>(reader).await, PartyUpdate::Disband { reason: 0 }));
}

/// The first player puts the hunter outfit on and takes it off again. Each change
/// has a countdown and ends with a new entry into the world. The second
/// one checks what a client nearby receives, and in which order. The official
/// client stops on 3038 or 3039 for a character that was just taken away.
async fn verify_outfit(scenario: &str, name: &str, reader: &mut Reader, writer: &mut Writer) -> Result<(), Box<dyn std::error::Error>> {
    const OUTFIT: u32 = 2166;
    let peer = verify_proximity(scenario, name, reader, writer).await?;
    if scenario == "outfit-hold" {
        // Let the watcher finish loading first.
        tokio::time::sleep(Duration::from_secs(2)).await;
        for (source, target) in [(17, 8), (8, 17)] {
            writer.write_packet(InventoryOperation { data: InventoryOperationRequest::Move { source, target, amount: 1 } }).await?;
            // The answer comes when the countdown of ten seconds ends, never before.
            let asked = Instant::now();
            writer.write_packet(KeepAlive).await?;
            let result = receive_for::<InventoryOperationResult>(reader, Duration::from_secs(15)).await;
            assert!(matches!(result, InventoryOperationResult::Success(InventoryOperationResponseData::UpdateSlots { .. })), "{result:?}");
            assert!(asked.elapsed() >= Duration::from_secs(9), "changed after {:?}", asked.elapsed());
            // Then the character enters the world again.
            receive::<WorldReset>(reader).await;
            writer.write_packet(WorldResetReady).await?;
            receive_spawn(reader).await;
            writer.write_packet(FinishLoading).await?;
            receive::<CharacterFinished>(reader).await;
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        println!("PASS {name} put the outfit on and took it off");
        return Ok(());
    }
    let (mut known, mut spawns) = (true, Vec::new());
    let mut start = None;
    let (began, mut alive) = (Instant::now(), tokio::time::interval(Duration::from_secs(5)));
    while spawns.len() < 2 {
        let packet = match tokio::select! {
            packet = reader.next_packet() => packet,
            _ = alive.tick() => {
                writer.write_packet(KeepAlive).await?;
                assert!(began.elapsed() < Duration::from_secs(45), "only saw {spawns:?}");
                continue;
            },
        } {
            Ok(packet) => packet,
            Err(InStreamError::UnmatchedOpcode(_)) => continue,
            Err(error) => panic!("reading outfit traffic: {error}"),
        };
        match packet.opcode() {
            GroupEntitySpawnStart::ID => start = Some(packet.into_packet::<GroupEntitySpawnStart>().unwrap().kind),
            GroupEntitySpawnData::ID => {
                for entry in packet.into_packet::<GroupEntitySpawnData>().unwrap().content {
                    match entry {
                        GroupSpawnDataContent::Despawn { id } if id == peer => {
                            assert_eq!(start, Some(GroupSpawnType::Despawn));
                            println!("{name} received 3019 despawn {peer:08x}");
                            assert!(std::mem::replace(&mut known, false), "despawned twice");
                        },
                        GroupSpawnDataContent::Spawn {
                            data: EntityTypeSpawnData::Character { unique_id, name: shown, equipment, .. },
                        } if unique_id == peer => {
                            println!("{name} received 3019 spawn {peer:08x} as {shown}");
                            assert!(!std::mem::replace(&mut known, true), "spawned twice");
                            spawns.push((shown, equipment.iter().any(|item| item.item_id == OUTFIT)));
                        },
                        _ => {},
                    }
                }
            },
            CharacterEquipmentUpdate::ID => {
                let change = packet.into_packet::<CharacterEquipmentUpdate>().unwrap();
                println!("{name} received 3038 {change:?}, character known: {known}");
                assert!(change.entity != peer || known, "3038 for a character that was taken away");
            },
            CharacterEquipmentRemove::ID => {
                let change = packet.into_packet::<CharacterEquipmentRemove>().unwrap();
                println!("{name} received 3039 {change:?}, character known: {known}");
                assert!(change.entity != peer || known, "3039 for a character that was taken away");
            },
            _ => {},
        }
    }
    assert_eq!(spawns, [("*GreyFox".to_owned(), true), ("NearBow".to_owned(), false)]);
    println!("PASS {name} saw the outfit go on and off without a packet for an absent character");
    Ok(())
}

async fn verify_party(
    scenario: &str, name: &str, own: u32, reader: &mut Reader, writer: &mut Writer,
) -> Result<(), Box<dyn std::error::Error>> {
    let peer = verify_proximity(scenario, name, reader, writer).await?;
    let leader = scenario == "party-hold";
    verify_wall(leader, if leader { own } else { peer }, reader, writer).await?;
    if leader {
        writer.write_packet(PerformAction::Do(DoActionType::Trace { target: ActionTarget::Entity(peer) })).await?;
        assert!(matches!(receive::<PerformActionResponse>(reader).await, PerformActionResponse::Do(DoActionResponseCode::Success)));
        writer.write_packet(PerformAction::Stop).await?;
        // The official client invites, trades and recruits only a selected player.
        writer.write_packet(TargetEntity { unique_id: peer }).await?;
        assert!(matches!(receive::<TargetEntityResponse>(reader).await.result, TargetEntityResult::Success(_)));
        println!("PASS a selected player is answered");
        writer.write_packet(PartyMatchingListRequest { page: 0 }).await?;
        let list = receive::<PartyMatchingList>(reader).await;
        assert!(matches!(list, PartyMatchingList::Success { page: 0, page_count: 1, entries } if entries.is_empty()));
        println!("PASS stock Trace request stays connected and Party Matching list responds");
        if std::env::var_os("SR_VERIFY_ATTENDANCE").is_some() {
            verify_attendance(reader, writer, false).await?;
        }
    } else {
        writer.write_packet(PartyCreateRequest { target: peer, settings: 4 }).await?;
        assert_eq!(receive::<PartyCreateResponse>(reader).await, PartyCreateResponse::Failure { reason: 0x2c0a });
        println!("PASS a party cannot be founded below level 5");
    }
    verify_party_matching(leader, reader, writer).await?;
    for round in 0..4 {
        if leader && round == 1 {
            writer.write_packet(PartyInviteRequest { target: peer }).await?;
            assert!(matches!(receive::<PartyInviteResponse>(reader).await, PartyInviteResponse::Success));
        } else if leader {
            writer.write_packet(PartyCreateRequest { target: peer, settings: 4 }).await?;
            let expected = if round == 0 { PartyCreateResponse::Failure { reason: 0x2c0c } }
                else { PartyCreateResponse::Success { own_uid: own } };
            assert_eq!(receive::<PartyCreateResponse>(reader).await, expected);
        } else {
            match receive::<PartyInvitation>(reader).await {
                PartyInvitation::Join { inviter, settings: 4 } if round == 1 => assert_eq!(inviter, peer),
                PartyInvitation::Create { inviter, settings: 4 } if round != 1 => assert_eq!(inviter, peer),
                other => panic!("Unexpected party invitation {other:?}"),
            }
            let answer = if round == 0 { InvitationAnswer::Decline { reason: 0x2c0c } }
                else { InvitationAnswer::Accept { answer: 1 } };
            writer.write_packet(answer).await?;
        }
        if round == 0 { continue; }
        let (bow, sword) = if leader { (own, peer) } else { (peer, own) };
        check_party_snapshot(reader, own, bow, sword).await;
        match round {
            1 => {
                if leader {
                    writer.write_packet(ChatMessage { target: ChatTarget::Party, index: 21, contains_link: false,
                        unknown: 0, recipient: None, message: "party fixture".into() }).await?;
                    assert!(matches!(receive::<ChatMessageResponse>(reader).await.result, ChatMessageResult::Success));
                } else {
                    let chat = receive::<ChatUpdate>(reader).await;
                    assert!(matches!(chat.source, ChatSource::Party { sender } if sender == "NearBow"));
                    assert_eq!(chat.message, "party fixture");
                    writer.write_packet(PartyLeaveRequest).await?;
                }
                check_party_removal(reader, sword, 2).await;
            },
            2 => {
                if leader { writer.write_packet(PartyKickRequest { target: sword }).await?; }
                check_party_removal(reader, sword, 4).await;
            },
            _ => {
                if leader { check_party_removal(reader, sword, 1).await; }
            },
        }
    }
    println!("PASS {name} party invite, reject, roster, chat, leave, kick and disconnect cleanup");
    Ok(())
}

/// The first ice wall (99) stays on until its caster switches it off. Both
/// players see it start and end.
async fn verify_wall(
    casts: bool, caster: u32, reader: &mut Reader, writer: &mut Writer,
) -> Result<(), Box<dyn std::error::Error>> {
    if casts {
        writer.write_packet(PerformAction::Do(DoActionType::UseSkill { ref_id: 99, target: ActionTarget::None })).await?;
    }
    let wall = receive::<TimedItemBuffAdded>(reader).await;
    assert_eq!((wall.entity, wall.skill_id, wall.timer_mode), (caster, 99, 1));
    if casts {
        writer.write_packet(PerformAction::Do(DoActionType::CancelBuff { ref_id: 99, target: ActionTarget::None })).await?;
    }
    let ended = receive::<SingleBuffRemoved>(reader).await;
    assert_eq!((ended.count, ended.token), (1, wall.token));
    println!("PASS B0BD and B072 show the ice wall of {}", if casts { "its caster" } else { "somebody else" });
    Ok(())
}

async fn verify_party_matching(leader: bool, reader: &mut Reader, writer: &mut Writer) -> Result<(), Box<dyn std::error::Error>> {
    let verify_loot = std::env::var_os("SR_VERIFY_PARTY_LOOT").is_some();
    if leader {
        let form = PartyMatchingForm { listing: 0, party: 0, details: PartyMatchingSettings {
            settings: if verify_loot { 6 } else { 4 }, purpose: 1, min_level: 1, max_level: 30, title: "Initial party".into(),
        }};
        writer.write_packet(PartyMatchingPublish { form }).await?;
        let PartyMatchingFormResult::Success { mut form } = receive::<PartyMatchingPublished>(reader).await.result
        else { panic!("matching publish failed") };
        assert_ne!(form.listing, 0);
        let listing = form.listing;
        // A listing alone does not form a party yet.
        assert_silent(reader, &[PartyJoinResponse::ID, PartySnapshot::ID]).await;
        form.details.title = "Updated party".into();
        writer.write_packet(PartyMatchingEdit { form }).await?;
        assert!(matches!(receive::<PartyMatchingEdited>(reader).await.result,
            PartyMatchingFormResult::Success { form } if form.details.title == "Updated party"));
        let rejected = receive::<PartyMatchingPrompt>(reader).await;
        assert_eq!((rejected.listing, rejected.applicant.name.as_str()), (listing, "NearSword"));
        writer.write_packet(PartyMatchingAnswer {
            request: rejected.request, applicant_uid: rejected.applicant_uid, answer: 0,
        }).await?;
        let approved = receive::<PartyMatchingPrompt>(reader).await;
        assert_ne!(approved.request, rejected.request);
        writer.write_packet(PartyMatchingAnswer {
            request: approved.request, applicant_uid: approved.applicant_uid.wrapping_add(1), answer: 1,
        }).await?;
        writer.write_packet(PartyMatchingAnswer {
            request: approved.request, applicant_uid: approved.applicant_uid, answer: 1,
        }).await?;
        let formed = receive::<PartySnapshot>(reader).await;
        assert!(formed.members.len() == 2 && formed.members.iter().any(|member| member.uid == approved.applicant_uid));
        let own = formed.members.iter().find(|member| member.uid != approved.applicant_uid).unwrap().uid;
        if verify_loot {
            writer.write_packet(GmCommand::Invincible).await?;
            assert!(matches!(receive::<GmResponse>(reader).await.result, GmResponseResult::Success(_)));
            for index in 0..2 {
                attack_quest_monster(reader, writer, 1933).await?;
                let drop_uid = timeout(Duration::from_secs(35), async {
                    loop {
                        for entry in receive_for::<GroupEntitySpawnData>(reader, Duration::from_secs(33)).await.content {
                            if let GroupSpawnDataContent::Spawn {
                                data: EntityTypeSpawnData::ConsumableItem { ref_id: 38989, unique_id, owner, .. },
                            } = entry {
                                // Each member sees a shared item as their own, so that pets collect it.
                                assert_eq!(owner, Some(own));
                                return unique_id;
                            }
                        }
                    }
                }).await?;
                writer.write_packet(InventoryOperation {
                    data: InventoryOperationRequest::PickupItem { unique_id: drop_uid },
                }).await?;
                if index == 0 {
                    assert!(matches!(receive::<InventoryOperationResult>(reader).await,
                        InventoryOperationResult::Success(InventoryOperationResponseData::PickupItem(_))));
                    tokio::time::sleep(Duration::from_millis(1100)).await;
                }
            }
            let loot = receive_for::<PartyLoot>(reader, Duration::from_secs(8)).await;
            assert_eq!(loot, PartyLoot { member: approved.applicant_uid, item: 38989, amount: LootAmount::Stack(1) });
            let message = receive_for::<ChatUpdate>(reader, Duration::from_secs(8)).await;
            assert!(matches!(message.source, ChatSource::PrivateMessage { sender } if sender == "NearSword"));
            println!("PASS the picker reads who got the shared item");
        }
        writer.write_packet(PartyMatchingDelete { listing }).await?;
        assert!(matches!(receive::<PartyMatchingDeleted>(reader).await, PartyMatchingDeleted::Success { listing: deleted } if deleted == listing));
        writer.write_packet(PartyMatchingListRequest { page: 0 }).await?;
        assert!(matches!(receive::<PartyMatchingList>(reader).await, PartyMatchingList::Success { entries, .. } if entries.is_empty()));
        writer.write_packet(PartyLeaveRequest).await?;
    } else {
        let listing = timeout(Duration::from_secs(8), async {
            loop {
                writer.write_packet(PartyMatchingListRequest { page: 0 }).await.unwrap();
                let PartyMatchingList::Success { entries, .. } = receive::<PartyMatchingList>(reader).await else { panic!("matching list failed") };
                if let Some(entry) = entries.into_iter().find(|entry| entry.details.title == "Updated party") {
                    assert_eq!((entry.leader_name.as_str(), entry.member_count, entry.details.max_level), ("NearBow", 1, 30));
                    break entry.listing;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }).await?;
        writer.write_packet(PartyMatchingInspect { listing }).await?;
        assert!(matches!(receive::<PartyMatchingMembers>(reader).await,
            PartyMatchingMembers::Success { members } if members.len() == 1 && members[0].name == "NearBow"));
        writer.write_packet(PartyMatchingDelete { listing }).await?;
        assert!(matches!(receive::<PartyMatchingDeleted>(reader).await, PartyMatchingDeleted::Failure { reason: 0x2c1d }));
        writer.write_packet(PartyMatchingApply { listing }).await?;
        assert!(matches!(receive::<PartyMatchingResult>(reader).await, PartyMatchingResult::Answered { result: 0 }));
        writer.write_packet(PartyMatchingApply { listing }).await?;
        assert!(matches!(receive::<PartyMatchingResult>(reader).await, PartyMatchingResult::Answered { result: 1 }));
        receive::<PartyJoinResponse>(reader).await;
        assert_eq!(receive::<PartySnapshot>(reader).await.members.len(), 2);
        if verify_loot {
            let loot = receive_for::<PartyLoot>(reader, Duration::from_secs(75)).await;
            assert_eq!((loot.item, loot.amount), (38989, LootAmount::Stack(1)));
            println!("PASS the other member reads who got the shared item");
            assert!(matches!(receive_for::<InventoryOperationResult>(reader, Duration::from_secs(75)).await,
                InventoryOperationResult::Success(InventoryOperationResponseData::PickupItem(_))));
            writer.write_packet(ChatMessage { target: ChatTarget::PrivateMessage, index: 20, contains_link: false,
                unknown: 0, recipient: Some("NearBow".into()), message: "received shared token".into() }).await?;
            assert!(matches!(receive::<ChatMessageResponse>(reader).await.result, ChatMessageResult::Success));
        }
    }
    loop {
        if matches!(receive::<PartyUpdate>(reader).await, PartyUpdate::Disband { .. }) {
            break;
        }
    }
    println!("PASS Party Matching publish, edit, list, apply, decline, approve, and leader-only deletion");
    Ok(())
}

async fn verify_attendance(reader: &mut Reader, writer: &mut Writer, already_checked: bool) -> Result<(), Box<dyn std::error::Error>> {
    use chrono::Datelike;
    let today = chrono::Utc::now().date_naive();
    let bit = 1u32 << today.day0();
    if !already_checked {
        writer.write_packet(AttendanceRequest::CheckIn).await?;
        assert!(matches!(receive::<AttendanceResponse>(reader).await, AttendanceResponse::CheckIn { result: 1 }));
    }
    writer.write_packet(AttendanceRequest::CheckIn).await?;
    assert!(matches!(receive::<AttendanceResponse>(reader).await, AttendanceResponse::CheckIn { result: 2 }));
    writer.write_packet(AttendanceRequest::Calendar).await?;
    let AttendanceResponse::Calendar { first_year, first_month, months } = receive::<AttendanceResponse>(reader).await
    else { panic!("expected attendance calendar") };
    assert_eq!((first_year, first_month), (today.year() as u32, 1));
    assert_eq!(months[today.month0() as usize] & bit, bit);
    println!("PASS attendance date persisted and a second daily check-in was rejected");
    Ok(())
}

async fn receive_life(reader: &mut Reader, uid: u32, expected: AliveState) {
    receive_life_for(reader, uid, expected, Duration::from_secs(10)).await;
}

async fn receive_life_for(reader: &mut Reader, uid: u32, expected: AliveState, limit: Duration) {
    loop {
        let state = receive_for::<EntityUpdateState>(reader, limit).await;
        if state.unique_id == uid {
            if let UpdatedState::Life(life) = state.update {
                assert_eq!(life, expected);
                return;
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let address = std::env::args().nth(1).ok_or("Agent address required")?;
    let scenario = std::env::args().nth(2).ok_or("Scenario required")?;
    assert!(matches!(
        scenario.as_str(),
        "market" | "market-relog" | "rusty-rat" | "fight" | "recover" | "abort" | "relog" | "closed" | "combat" | "appoint" | "appoint-closed" | "appoint-tax" | "monster-sync" | "monster-town"
            | "macro-save" | "macro-relog" | "proximity-hold" | "proximity-join" | "party-hold" | "party-join" | "attendance-relog"
            | "outfit-hold" | "outfit-join"
            | "scroll" | "scroll-closed" | "scroll-lock" | "travel" | "travel-denied" | "travel-abort" | "travel-relog"
            | "quest-offer" | "quest-hunt" | "quest-finish" | "quest-relog" | "quest-closed" | "quest-hold" | "quest-duplicate"
            | "quest-follow-offer" | "quest-follow-partial" | "quest-follow-hunt" | "quest-follow-abandon"
            | "quest-follow-finish" | "quest-follow-relog"
            | "quest-collection-inactive" | "quest-collection-offer" | "quest-collection-full"
            | "quest-collection-partial" | "quest-collection-abandon" | "quest-collection-hunt"
            | "quest-collection-finish" | "quest-collection-relog"
    ));
    let is_travel = scenario.starts_with("travel");
    let initial_gold: u64 = if is_travel { std::env::var("SR_TRAVEL_GOLD")?.parse()? } else { 12345 };
    let destination: u16 = std::env::var("SR_RECOVERY_REGION")?.parse()?;
    let corpse_region: u16 = std::env::var("SR_CORPSE_REGION")?.parse()?;
    let token = std::env::var("SR_JOIN_PROBE_TOKEN")?.parse()?;
    let username = std::env::var("SR_JOIN_PROBE_USER")?;
    let name = std::env::var("SR_JOIN_PROBE_CHAR")?;
    let pk2 = Pk2::open_readonly(std::env::var("SR_JOIN_MEDIA")?, "169841")?;
    let items = Box::leak(Box::new(load_item_map(&pk2)?));
    silkroad_protocol::runtime::initialize_stone_ids(
        items.iter().map(|item| (item.common.ref_id, item.common.type_id)),
    );
    silkroad_protocol::runtime::initialize_equipment_ids(
        items
            .iter()
            .filter(|item| {
                matches!(
                    ObjectType::from_type_id(&item.common.type_id),
                    Some(ObjectType::Item(ObjectItem::Equippable(_) | ObjectItem::Pet(_)))
                )
            })
            .map(|item| item.common.ref_id)
            .collect::<std::collections::HashSet<_>>(),
    );
    let characters = Box::leak(Box::new(load_character_map(&pk2)?));
    silkroad_protocol::world::register_trader_refs(characters.iter().map(|c| (c.common.ref_id, c.common.id.as_str())));
    if scenario == "monster-sync" {
        let gold = Box::leak(Box::new(silkroad_data::gold::load_gold_map(&pk2)?));
        verify_level_tokens(items, characters, gold);
    }
    register_ref_id(
        items
            .iter()
            .map(|item| &item.common)
            .chain(characters.iter().map(|character| &character.common))
            .filter_map(|entry| ObjectType::from_type_id(&entry.type_id).map(|kind| (entry.ref_id, kind)))
            .collect(),
    );
    let gates = load_teleport_map(&pk2)?;
    let buildings = load_teleport_buildings(&pk2)?;
    let fortresses = load_fortress_gates(&pk2)?;
    register_teleport_gate_refs(
        gates.values().filter_map(|gate| {
            let ref_id = u32::from(gate.npc_id?.get());
            let building = buildings.find_id(ref_id)?;
            (gate.active && building.common.service
                && building.common.type_id == silkroad_definitions::TypeId(4, 1, 1, 0))
                .then(|| (ref_id, fortresses.contains(&gate.code)))
        }).collect(),
    );
    let registry = PacketRegistry::builder()
        .register_passive_handshake()
        .register::<IdentityInformation>()
        .register::<AuthRequest>()
        .register::<AuthResponse>()
        .register::<CharacterJoinRequest>()
        .register::<CharacterJoinResponse>()
        .register::<CharacterSpawnStart>()
        .register::<CharacterSpawn>()
        .register::<CharacterSpawnEnd>()
        .register::<CelestialUpdate>()
        .register::<FinishLoading>()
        .register::<CharacterFinished>()
        .register::<EntityUpdateState>()
        .register::<GmCommand>()
        .register::<GmResponse>()
        .register::<PerformAction>()
        .register::<PerformActionResponse>()
        .register_incoming::<PartyInvitation>()
        .register_outgoing::<InvitationAnswer>()
        .register_outgoing::<PartyCreateRequest>()
        .register_outgoing::<PartyInviteRequest>()
        .register_incoming::<PartyInviteResponse>()
        .register_incoming::<PartyLoot>()
        .register_outgoing::<PartyLeaveRequest>()
        .register_outgoing::<PartyKickRequest>()
        .register_outgoing::<PartyMatchingListRequest>()
        .register_outgoing::<PartyMatchingPublish>()
        .register_outgoing::<PartyMatchingEdit>()
        .register_outgoing::<PartyMatchingDelete>()
        .register_outgoing::<PartyMatchingApply>()
        .register_outgoing::<PartyMatchingAnswer>()
        .register_outgoing::<PartyMatchingInspect>()
        .register::<PartyCreateResponse>()
        .register::<PartyJoinResponse>()
        .register::<PartySnapshot>()
        .register::<PartyUpdate>()
        .register::<PartyMatchingList>()
        .register::<PartyMatchingPublished>()
        .register::<PartyMatchingEdited>()
        .register::<PartyMatchingDeleted>()
        .register_incoming::<PartyMatchingPrompt>()
        .register::<PartyMatchingResult>()
        .register::<PartyMatchingMembers>()
        .register_outgoing::<ChatMessage>()
        .register::<ChatMessageResponse>()
        .register::<ChatUpdate>()
        .register_outgoing::<AttendanceRequest>()
        .register_incoming::<AttendanceResponse>()
        .register::<InventoryOperation>()
        .register::<InventoryOperationResult>()
        .register::<ConsignmentList>()
        .register::<ConsignmentResponse>()
        .register::<ConsignmentRates>()
        .register::<ConsignmentSearch>()
        .register::<ConsignmentSearchResponse>()
        .register::<ConsignmentRegister>()
        .register::<ConsignmentRegisterResponse>()
        .register::<ConsignmentCancel>()
        .register::<ConsignmentCancelResponse>()
        .register::<ConsignmentClose>()
        .register::<ConsignmentCloseResponse>()
        .register::<GroupEntitySpawnStart>()
        .register::<GroupEntitySpawnData>()
        .register::<GroupEntitySpawnEnd>()
        .register::<RebirthRequest>()
        .register::<WorldReset>()
        .register::<WorldResetReady>()
        .register::<SetReturnPoint>()
        .register::<SetReturnPointResult>()
        .register::<TargetEntity>()
        .register::<TargetEntityResponse>()
        .register::<NpcTalkRequest>()
        .register::<NpcTalkResponse>()
        .register::<AbandonQuest>()
        .register::<AbandonQuestResult>()
        .register::<QuestDialogue>()
        .register::<QuestDialogueSelection>()
        .register::<QuestMapMarker>()
        .register::<RemoveQuestMarker>()
        .register::<QuestProgressUpdate>()
        .register::<QuestNotice>()
        .register::<ReceiveExperience>()
        .register::<CharacterPointsUpdate>()
        .register::<GateTravel>()
        .register::<GateTravelResult>()
        .register::<ItemUseRequest>()
        .register::<CancelReturn>()
        .register::<CancelReturnResult>()
        .register::<PlayerMovementRequest>()
        .register::<ItemUseResponse>()
        .register::<EntityMovementInterrupt>()
        .register::<PerformActionUpdate>()
        .register::<TimedItemBuffAdded>()
        .register::<SingleBuffRemoved>()
        .register::<KeepAlive>()
        .register::<UnTargetEntityResponse>()
        .register::<MacroStatus>()
        .register::<MacroRequest>()
        .register::<MacroResponse>()
        .register::<PlayerMovementResponse>()
        .register::<CharacterEquipmentUpdate>()
        .register::<CharacterEquipmentRemove>()
        .build()?;
    let (mut reader, mut writer) = TcpStream::connect(address).await?.into_silkroad_stream(registry);
    silkroad_protocol::wire_entity::WireEntityCatalog::install(&reader.context());
    PassiveSecuritySetup::handle(&mut reader, &mut writer).await?;
    writer
        .write_packet(IdentityInformation::new("SR_Client".into(), 0))
        .await?;
    receive::<IdentityInformation>(&mut reader).await;
    writer
        .write_packet(AuthRequest {
            token,
            username,
            password: String::new(),
            unknown: 0,
            mac_bytes: [0; 6],
        })
        .await?;
    assert!(matches!(
        receive::<AuthResponse>(&mut reader).await.result,
        AuthResult::Success { .. }
    ));
    writer
        .write_packet(CharacterJoinRequest {
            character_name: name.clone(),
        })
        .await?;
    let join = receive::<CharacterJoinResponse>(&mut reader).await.result;
    if scenario == "quest-duplicate" {
        // The new sign-in takes over. The fixture checks that the old session closed.
        assert!(matches!(join, CharacterJoinResult::Success));
        println!("PASS a new sign-in takes the character over");
        return Ok(());
    }
    assert!(matches!(join, CharacterJoinResult::Success));
    let spawn = receive_spawn(&mut reader).await;
    assert_eq!(spawn.character_name, name);
    assert_eq!(spawn.jid, spawn.unique_id, "the own ID in parties, drops and arenas");
    if scenario == "rusty-rat" {
        let rat = characters.find_id(60001).expect("load the matching test Media pack");
        assert_eq!(rat.common.id, "MOB_RUSTY_RAT");
        assert_eq!(rat.skills, [60101, 60102, 60103]);
        writer.write_packet(FinishLoading).await?;
        receive::<CharacterFinished>(&mut reader).await;
        let uid = attack_quest_monster(&mut reader, &mut writer, rat.common.ref_id).await?;
        let mut seen = Vec::new();
        timeout(Duration::from_secs(24), async {
            while seen.len() < 4 {
                if let PerformActionUpdate::Success { source, target, skill_id, .. } =
                    receive::<PerformActionUpdate>(&mut reader).await
                {
                    if source == uid {
                        assert_eq!(target, spawn.unique_id);
                        seen.push(skill_id);
                        writer.write_packet(KeepAlive).await.unwrap();
                    }
                }
            }
        }).await?;
        assert_eq!(seen, [60101, 60102, 60103, 60101]);
        println!("PASS GM spawn and Rusty Rat rotation {seen:?}");
        return Ok(());
    }
    if scenario == "fight" {
        return watch_fight(&spawn, &mut reader, &mut writer).await;
    }
    if scenario.starts_with("proximity-") {
        // What the own avatar window shows after a login.
        let window: Vec<_> = spawn.avatar_items.items.iter().flat_map(|bag| &bag.inner)
            .map(|item| (item.slot, item.content_data.res_id)).collect();
        let expected: &[(u8, u32)] = if scenario == "proximity-hold" { &[(0, AVATAR_HAT)] } else { &[] };
        assert_eq!((spawn.avatar_items.size, &window[..]), (5, expected));
        verify_proximity(&scenario, &name, &mut reader, &mut writer).await?;
        return Ok(());
    }
    if scenario.starts_with("outfit-") {
        return verify_outfit(&scenario, &name, &mut reader, &mut writer).await;
    }
    if scenario.starts_with("party-") {
        verify_party(&scenario, &name, spawn.unique_id, &mut reader, &mut writer).await?;
        return Ok(());
    }
    if scenario == "attendance-relog" {
        writer.write_packet(FinishLoading).await?;
        receive::<CharacterFinished>(&mut reader).await;
        verify_attendance(&mut reader, &mut writer, true).await?;
        let events = &spawn.attendance_events;
        assert_eq!(events.iter().map(|m| m.required_days).collect::<Vec<_>>(), [1, 3, 5, 7, 14, 21, 28]);
        let gift = events[0].id;
        writer.write_packet(AttendanceRequest::Rewards).await?;
        assert!(matches!(receive::<AttendanceResponse>(&mut reader).await,
            AttendanceResponse::Rewards { items } if items == [gift]));
        writer.write_packet(AttendanceRequest::GiftList { page: gift }).await?;
        let AttendanceResponse::GiftList { gifts } = receive::<AttendanceResponse>(&mut reader).await else {
            panic!("Missing day-one gift list");
        };
        assert_eq!(gifts.len(), 1);
        assert!(gifts[0].name == "ITEM_MALL_MOVE_SPEED_UP_100" && gifts[0].value == 5);
        for expected in [1, 3] {
            writer.write_packet(AttendanceRequest::ClaimGift { gift, selection: 1 }).await?;
            assert!(matches!(receive::<AttendanceResponse>(&mut reader).await,
                AttendanceResponse::GiftResult { result } if result == expected));
        }
        println!("PASS five milestones, claimed {} x{} once after reconnect", gifts[0].name, gifts[0].value);
        return Ok(());
    }
    if scenario.starts_with("market") {
        return verify_market(scenario == "market-relog", &mut reader, &mut writer).await;
    }
    if scenario.starts_with("macro-") {
        verify_macro(&scenario, &mut reader, &mut writer).await?;
        return Ok(());
    }
    if scenario == "quest-hold" {
        writer.write_packet(FinishLoading).await?;
        receive::<CharacterFinished>(&mut reader).await;
        let release = std::path::PathBuf::from(std::env::var("SR_QUEST_RELEASE")?);
        println!("Holding quest character");
        timeout(Duration::from_secs(30), async {
            loop {
                match reader.next_packet().await {
                    Ok(_) | Err(InStreamError::UnmatchedOpcode(_)) => {},
                    Err(_) => break,
                }
            }
        }).await?;
        assert!(!release.exists(), "the old session outlived the new sign-in");
        println!("PASS the old session was closed by the new sign-in");
        return Ok(());
    }
    if scenario.starts_with("quest-collection-") {
        collection_scenario(&scenario, &spawn, &mut reader, &mut writer).await?;
        return Ok(());
    }
    if scenario.starts_with("quest-follow-") {
        followup_quest_scenario(&scenario, &spawn, &NpcPosition::from(&pk2)?, &mut reader, &mut writer).await?;
        return Ok(());
    }
    if scenario.starts_with("quest-") {
        quest_scenario(&scenario, &spawn, &NpcPosition::from(&pk2)?, &mut reader, &mut writer).await?;
        return Ok(());
    }
    // A join gives back exactly what was saved.
    let saved = std::env::var("SR_RECOVERY_VITALS")?;
    assert_eq!(format!("{}|{}", spawn.hp, spawn.mp), saved);
    if scenario == "monster-town" {
        assert_eq!((spawn.gold, spawn.sp), (initial_gold, 7));
        assert!(spawn.exp > 12 && spawn.sp_exp > 31);
    } else {
        assert_eq!(
            (spawn.gold, spawn.exp, spawn.sp, spawn.sp_exp),
            (initial_gold, 12, 7, 31)
        );
    }
    let joined = Instant::now();
    writer.write_packet(FinishLoading).await?;
    if scenario == "travel-relog" {
        assert_eq!(spawn.position.region, destination);
        assert_eq!(spawn.hp, 1);
        receive::<CharacterFinished>(&mut reader).await;
        println!("PASS travel relog at region {destination} with {initial_gold} Gold and unchanged HP/MP");
        return Ok(());
    }
    if scenario.starts_with("appoint") || is_travel {
        assert_eq!(spawn.hp, 1);
        assert_eq!(spawn.position.region, corpse_region);
        let with_tax = scenario == "appoint-tax";
        let (gate_ref, gate_xyz) = if is_travel {
            (std::env::var("SR_TRAVEL_REF")?.parse()?, (
                std::env::var("SR_TRAVEL_X")?.parse()?,
                std::env::var("SR_TRAVEL_Y")?.parse()?,
                std::env::var("SR_TRAVEL_Z")?.parse()?,
            ))
        } else if with_tax {
            (2094, (1254.0, -6.0, 1374.0))
        } else {
            (2095, (962.0, -35.0, 8.0))
        };
        let unique_id = timeout(Duration::from_secs(10), async {
            let mut loaded = false;
            let mut gate = None;
            loop {
                match reader.next_packet().await {
                    Ok(packet) if packet.opcode() == CharacterFinished::ID => loaded = true,
                    Ok(packet) if packet.opcode() == GroupEntitySpawnData::ID => {
                        for entry in packet.into_packet::<GroupEntitySpawnData>().unwrap().content {
                            if let GroupSpawnDataContent::Spawn {
                                data: EntityTypeSpawnData::TeleportGate {
                                    ref_id, unique_id, position, structure_flags, state, runtime_data,
                                },
                            } = entry {
                                if ref_id == gate_ref {
                                    assert_eq!(position.region, corpse_region);
                                    assert_eq!((position.pos_x, position.pos_y, position.pos_z), gate_xyz);
                                    assert_eq!((structure_flags, state, runtime_data), ([0; 3], 1, [0; 2]));
                                    gate = Some(unique_id);
                                }
                            }
                        }
                    },
                    Ok(_) | Err(InStreamError::UnmatchedOpcode(_)) => {},
                    Err(error) => panic!("reading gate spawn: {error}"),
                }
                if let (true, Some(uid)) = (loaded, gate) {
                    return uid;
                }
            }
        }).await?;
        if is_travel {
            let target = GateTravelTarget::City(std::env::var("SR_TRAVEL_TARGET")?.parse()?);
            let request = GateTravel { unique_id, target };
            writer.write_packet(request).await?;
            assert!(matches!(receive::<GateTravelResult>(&mut reader).await, GateTravelResult::Failure { .. }));
            writer.write_packet(TargetEntity { unique_id }).await?;
            let TargetEntityResult::Success(selection) = receive::<TargetEntityResponse>(&mut reader).await.result else {
                panic!("travel gate selection rejected");
            };
            let (menu, _) = selection.gate_menu().expect("city gate menu");
            writer.write_packet(GateTravel { unique_id: u32::MAX, target }).await?;
            assert!(matches!(receive::<GateTravelResult>(&mut reader).await, GateTravelResult::Failure { .. }));
            writer.write_packet(request).await?;
            let result = receive::<GateTravelResult>(&mut reader).await;
            if scenario == "travel-denied" {
                assert!(matches!(result, GateTravelResult::Failure { .. }));
                assert_silent(&mut reader, &[WorldReset::ID]).await;
                println!("PASS denied route at gate {gate_ref} with no reset");
                return Ok(());
            }
            assert_ne!(menu & (1 << 8), 0, "city travel option missing");
            assert_eq!(result, GateTravelResult::Success);
            assert_eq!(receive::<WorldReset>(&mut reader).await.region, destination);
            if scenario == "travel-abort" {
                println!("PASS disconnected before travel reset-ready");
                return Ok(());
            }
            writer.write_packet(WorldResetReady).await?;
            writer.write_packet(WorldResetReady).await?;
            let arrived = receive_spawn(&mut reader).await;
            let fare: u64 = std::env::var("SR_TRAVEL_FARE")?.parse()?;
            assert_eq!(arrived.position.region, destination);
            assert_eq!((arrived.hp, arrived.mp, arrived.gold), (spawn.hp, spawn.mp, initial_gold - fare));
            assert_eq!((arrived.exp, arrived.sp, arrived.sp_exp), (spawn.exp, spawn.sp, spawn.sp_exp));
            writer.write_packet(FinishLoading).await?;
            receive::<CharacterFinished>(&mut reader).await;
            receive_life(&mut reader, arrived.unique_id, AliveState::Alive).await;
            println!("PASS gate {gate_ref} -> {destination}, fare {fare}, 705A/B05A and world reload");
            return Ok(());
        }
        writer.write_packet(SetReturnPoint { unique_id }).await?;
        assert_eq!(receive::<SetReturnPointResult>(&mut reader).await, SetReturnPointResult::Failure { code: 1 });
        writer.write_packet(TargetEntity { unique_id }).await?;
        let TargetEntityResult::Success(selection) = receive::<TargetEntityResponse>(&mut reader).await.result else {
            panic!("gate selection rejected");
        };
        let closed = scenario == "appoint-closed";
        assert_eq!(selection.gate_menu(), Some((if closed { 1 } else { 0x181 }, with_tax.then_some(0))));
        writer.write_packet(SetReturnPoint { unique_id: u32::MAX }).await?;
        assert_eq!(receive::<SetReturnPointResult>(&mut reader).await, SetReturnPointResult::Failure { code: 1 });
        writer.write_packet(SetReturnPoint { unique_id }).await?;
        let expected = if closed { SetReturnPointResult::Failure { code: 1 } } else { SetReturnPointResult::Success };
        assert_eq!(receive::<SetReturnPointResult>(&mut reader).await, expected);
        println!("PASS gate {gate_ref}, B045 options/tax, unselected and forged UID rejected, B059 {expected:?}");
        return Ok(());
    }
    receive::<CharacterFinished>(&mut reader).await;
    if scenario.starts_with("scroll") {
        assert_eq!(spawn.position.region, corpse_region);
        let request = ItemUseRequest {
            slot: 18,
            type_id: [0x30, 0x0c, 3, 1],
            extra: vec![],
        };
        let potion = |slot| ItemUseRequest { slot, type_id: [0x30, 0x0c, 1, 1], extra: vec![] };
        if scenario == "scroll-lock" {
            // A healthy player keeps the pill. The script reads the number back.
            for slot in [20, 20 | 0x80] {
                writer.write_packet(ItemUseRequest { slot, type_id: [0x30, 0x0c, 2, 6], extra: vec![] }).await?;
                assert!(matches!(receive::<ItemUseResponse>(&mut reader).await, ItemUseResponse::Failure { error_code: 0x187a }));
            }
            println!("PASS Universal Pill refused without an abnormal state");
            writer.write_packet(request.clone()).await?;
            for slot in [19, 19 | 0x80] {
                writer.write_packet(potion(slot)).await?;
            }
            assert!(matches!(receive::<ItemUseResponse>(&mut reader).await, ItemUseResponse::Success { remaining_amount: 2, .. }));
            for _ in 0..2 {
                assert!(matches!(receive::<ItemUseResponse>(&mut reader).await, ItemUseResponse::Failure { .. }));
            }
            writer.write_packet(CancelReturn).await?;
            assert_eq!(receive::<CancelReturnResult>(&mut reader).await, CancelReturnResult::Success);
            writer.write_packet(potion(19)).await?;
            assert!(matches!(receive::<ItemUseResponse>(&mut reader).await, ItemUseResponse::Success { remaining_amount: 3, .. }));
            tokio::time::sleep(Duration::from_millis(1300)).await;
        }
        writer.write_packet(request).await?;
        let response = receive::<ItemUseResponse>(&mut reader).await;
        if scenario == "scroll-closed" {
            assert!(matches!(response, ItemUseResponse::Failure { .. }));
            assert_silent(&mut reader, &[EntityMovementInterrupt::ID]).await;
            println!("PASS Return Scroll refused a closed saved destination");
        } else {
            assert!(matches!(response, ItemUseResponse::Success { remaining_amount: 1, .. }));
            let started = std::time::Instant::now();
            if scenario == "scroll-lock" {
                for kind in [MovementTarget::direction(1, 0), MovementTarget::targetlocation(corpse_region, 1062, -35, 30)] {
                    writer.write_packet(PlayerMovementRequest { kind }).await?;
                }
                for slot in [19, 19 | 0x80] {
                    writer.write_packet(potion(slot)).await?;
                    assert!(matches!(receive::<ItemUseResponse>(&mut reader).await, ItemUseResponse::Failure { .. }));
                }
            }
            // The scroll needs its casting time. A client pings while it waits.
            let reset = {
                let waiting = receive_for::<WorldReset>(&mut reader, Duration::from_secs(45));
                tokio::pin!(waiting);
                loop {
                    tokio::select! {
                        reset = &mut waiting => break reset,
                        _ = tokio::time::sleep(Duration::from_secs(5)) => writer.write_packet(KeepAlive).await?,
                    }
                }
            };
            assert_eq!(reset.region, destination);
            writer.write_packet(WorldResetReady).await?;
            let arrived = receive_spawn(&mut reader).await;
            assert_eq!((arrived.unique_id, arrived.position.region), (spawn.unique_id, destination));
            if scenario == "scroll" {
                assert_only_rest(&spawn, &arrived, joined);
            }
            writer.write_packet(FinishLoading).await?;
            receive::<CharacterFinished>(&mut reader).await;
            if scenario == "scroll-lock" {
                writer.write_packet(potion(19 | 0x80)).await?;
                assert!(matches!(receive::<ItemUseResponse>(&mut reader).await, ItemUseResponse::Success { remaining_amount: 2, .. }));
                println!("PASS return lock, cancel, manual & automatic herb counts 4/3/2, elapsed {:?}", started.elapsed());
            }
            println!("PASS Return Scroll used the persisted gate and consumed one item");
        }
        return Ok(());
    }
    if scenario == "relog" {
        assert!(spawn.hp > 0);
        assert_eq!(spawn.position.region, destination);
        receive_life(&mut reader, spawn.unique_id, AliveState::Alive).await;
        writer
            .write_packet(RebirthRequest {
                mode: RebirthRequest::RETURN_POINT,
            })
            .await?;
        assert_silent(&mut reader, &[WorldReset::ID]).await;
        println!("PASS relog alive at region {destination}, progress unchanged, alive rebirth refused");
        return Ok(());
    }

    assert_eq!(spawn.position.region, corpse_region);
    if scenario == "monster-town" {
        writer.write_packet(GmCommand::SpawnMonster {
            ref_id: 1933, amount: 1, rarity: EntityRarity::default(),
        }).await?;
        assert!(matches!(receive::<GmResponse>(&mut reader).await.result, GmResponseResult::Success(_)));
        let uid = timeout(Duration::from_secs(10), async {
            loop {
                for entry in receive::<GroupEntitySpawnData>(&mut reader).await.content {
                    if let GroupSpawnDataContent::Spawn {
                        data: EntityTypeSpawnData::Monster { ref_id: 1933, unique_id, .. },
                    } = entry {
                        return unique_id;
                    }
                }
            }
        }).await?;
        writer.write_packet(PerformAction::Do(DoActionType::Attack {
            target: ActionTarget::Entity(uid),
        })).await?;
        assert!(matches!(receive::<PerformActionUpdate>(&mut reader).await, PerformActionUpdate::Failure(..)));
        assert_silent(&mut reader, &[PerformActionUpdate::ID]).await;
        assert_silent(&mut reader, &[PerformActionUpdate::ID]).await;
        println!("PASS 1v1 monster attack causes no damage inside the town");
        return Ok(());
    }
    if scenario == "monster-sync" {
        let mut instances: Vec<(u32, silkroad_protocol::movement::Position)> = Vec::new();
        for rank in [0, 1, 4, 0x10, 0x14] {
            writer.write_packet(GmCommand::SpawnMonster {
                ref_id: 1933, amount: 1, rarity: EntityRarity::try_from(rank).unwrap()
            }).await?;
            assert!(matches!(receive::<GmResponse>(&mut reader).await.result, GmResponseResult::Success(_)));
            let (uid, position) = timeout(Duration::from_secs(10), async {
                loop {
                    for entry in receive::<GroupEntitySpawnData>(&mut reader).await.content {
                        if let GroupSpawnDataContent::Spawn {
                            data: EntityTypeSpawnData::Monster { ref_id: 1933, unique_id, position, movement, rarity, .. }
                        } = entry {
                            if u8::from(rarity) == rank && !instances.iter().any(|(id, _)| *id == unique_id) {
                                assert!(matches!(movement, EntityMovementState::Standing { .. }));
                                return (unique_id, position);
                            }
                        }
                    }
                }
            }).await?;
            assert_eq!(position.region, spawn.position.region);
            // The first stands on the point. The others make room for each other, see agent/spacing.rs.
            let apart = |x: f32, z: f32| (position.pos_x - x).hypot(position.pos_z - z);
            let off = apart(spawn.position.pos_x, spawn.position.pos_z);
            assert!(off < if instances.is_empty() { 1.5 } else { 40.0 }, "entity {uid} is {off} from the point");
            for (other, place) in &instances {
                let room = apart(place.pos_x, place.pos_z);
                assert!(room > 10.0, "entity {uid} is {room} from {other}");
            }
            writer.write_packet(TargetEntity { unique_id: uid }).await?;
            assert!(matches!(receive::<TargetEntityResponse>(&mut reader).await.result, TargetEntityResult::Success(_)));
            println!("PASS 3019 standing spawn and B045 selection for rarity {rank:#04x}, entity {uid}");
            instances.push((uid, position));
        }

        timeout(Duration::from_secs(66), async {
            loop {
                let packet: PlayerMovementResponse = receive_for(&mut reader, Duration::from_secs(65)).await;
                if let Some((_, spawn_pos)) = instances.iter().find(|(id, _)| *id == packet.player_id) {
                    if let (Some(source), MovementDestination::Location { .. }) = (packet.source_position, packet.destination) {
                        assert_eq!(source.region, spawn_pos.region);
                        assert!((source.x as f32 / 10.0 - spawn_pos.pos_x).abs() < 8.0);
                        assert!((source.y - spawn_pos.pos_y).abs() < 20.0);
                        assert!((source.z as f32 / 10.0 - spawn_pos.pos_z).abs() < 8.0);
                        println!("PASS B021 patrol source matches the monster spawn at entity {}", packet.player_id);
                        break;
                    }
                }
            }
        }).await?;
        writer.write_packet(GmCommand::Invincible).await?;
        assert!(matches!(receive::<GmResponse>(&mut reader).await.result, GmResponseResult::Success(_)));
        writer.write_packet(GmCommand::SpawnMonster { ref_id: 1933, amount: 1, rarity: EntityRarity::default() }).await?;
        assert!(matches!(receive::<GmResponse>(&mut reader).await.result, GmResponseResult::Success(_)));
        let fresh = timeout(Duration::from_secs(10), async {
            loop {
                for entry in receive::<GroupEntitySpawnData>(&mut reader).await.content {
                    if let GroupSpawnDataContent::Spawn {
                        data: EntityTypeSpawnData::Monster { ref_id: 1933, unique_id, .. },
                    } = entry {
                        if !instances.iter().any(|(id, _)| *id == unique_id) {
                            return unique_id;
                        }
                    }
                }
            }
        }).await?;
        writer.write_packet(PerformAction::Do(DoActionType::Attack {
            target: ActionTarget::Entity(fresh),
        })).await?;
        let token_uid = timeout(Duration::from_secs(45), async {
            loop {
                let packet = receive_for::<GroupEntitySpawnData>(&mut reader, Duration::from_secs(44)).await;
                let mut token_uid = None;
                for entry in packet.content {
                    match entry {
                        GroupSpawnDataContent::Spawn {
                            data: EntityTypeSpawnData::ConsumableItem { ref_id: 38989, unique_id, owner, .. },
                        } => {
                            // The projection names the account of the only player here.
                            assert!(owner.is_some());
                            token_uid = Some(unique_id);
                        }
                        _ => {}
                    }
                }
                if let Some(uid) = token_uid { return uid; }
            }
        }).await?;
        writer.write_packet(InventoryOperation {
            data: InventoryOperationRequest::PickupItem { unique_id: token_uid },
        }).await?;
        assert!(matches!(receive::<InventoryOperationResult>(&mut reader).await,
            InventoryOperationResult::Success(InventoryOperationResponseData::PickupItem(_))));
        println!("PASS actual level-1 kill emitted a Monk's Token through 3019 and the player picked it up");
        return Ok(());
    }
    if scenario == "combat" {
        assert!((1..20).contains(&spawn.hp), "one fight has to kill");
        receive_life(&mut reader, spawn.unique_id, AliveState::Alive).await;
        writer
            .write_packet(GmCommand::SpawnMonster {
                ref_id: 1933,
                amount: 1,
                rarity: Default::default(),
            })
            .await?;
        assert!(matches!(
            receive::<GmResponse>(&mut reader).await.result,
            GmResponseResult::Success(_)
        ));
        let target = timeout(Duration::from_secs(10), async {
            loop {
                for entry in receive::<GroupEntitySpawnData>(&mut reader).await.content {
                    if let GroupSpawnDataContent::Spawn {
                        data:
                            EntityTypeSpawnData::Monster {
                                ref_id: 1933,
                                unique_id,
                                ..
                            },
                    } = entry
                    {
                        return unique_id;
                    }
                }
            }
        })
        .await?;
        writer
            .write_packet(PerformAction::Do(DoActionType::Attack {
                target: ActionTarget::Entity(target),
            }))
            .await?;
        receive_life(&mut reader, spawn.unique_id, AliveState::Dead).await;
        println!("PASS actual PvE retaliating monster caused 30BF Dead");
    } else {
        assert_eq!(spawn.hp, 0);
        assert_eq!(spawn.entity_state.alive, AliveState::Dead);
        receive_life(&mut reader, spawn.unique_id, AliveState::Dead).await;
        println!("PASS dead join preserved HP=0, MP=0 and 30BF Dead");
    }
    writer.write_packet(WorldResetReady).await?;
    writer.write_packet(RebirthRequest { mode: 0xff }).await?;
    assert_silent(&mut reader, &[WorldReset::ID, CharacterSpawnStart::ID]).await;

    writer
        .write_packet(RebirthRequest {
            mode: RebirthRequest::RETURN_POINT,
        })
        .await?;
    if scenario == "closed" {
        assert_silent(&mut reader, &[WorldReset::ID, CharacterSpawnStart::ID]).await;
        println!("PASS closed starter destination refused");
        return Ok(());
    }
    writer
        .write_packet(RebirthRequest {
            mode: RebirthRequest::RETURN_POINT,
        })
        .await?;
    let reset = receive::<WorldReset>(&mut reader).await;
    assert_eq!(reset.region, destination);
    writer.write_packet(FinishLoading).await?;
    assert_silent(
        &mut reader,
        &[WorldReset::ID, CharacterFinished::ID, CharacterSpawnStart::ID],
    )
    .await;
    if scenario == "abort" {
        println!("PASS disconnected before acknowledging world reset");
        return Ok(());
    }

    writer.write_packet(WorldResetReady).await?;
    writer.write_packet(WorldResetReady).await?;
    let restored = receive_spawn(&mut reader).await;
    assert_eq!(restored.unique_id, spawn.unique_id);
    assert_eq!(restored.position.region, destination);
    assert!(restored.hp > 0);
    // A rebirth fills the HP and gives no MP.
    let rested = restored.mp.checked_sub(spawn.mp).expect("rebirth took MP");
    assert!(rested <= rest_steps(&spawn, joined), "rebirth gave {rested} MP");
    assert_eq!(
        (restored.gold, restored.exp, restored.sp, restored.sp_exp),
        (spawn.gold, spawn.exp, spawn.sp, spawn.sp_exp)
    );
    let items = |data: &CharacterSpawn| {
        data.inventory
            .items
            .as_ref()
            .map(|inventory| inventory.inner.iter().map(|item| item.slot).collect::<Vec<_>>())
    };
    assert_eq!(items(&spawn), items(&restored));
    assert_silent(&mut reader, &[CharacterSpawnStart::ID, CharacterFinished::ID]).await;

    writer.write_packet(FinishLoading).await?;
    receive::<CharacterFinished>(&mut reader).await;
    receive_life(&mut reader, restored.unique_id, AliveState::Alive).await;
    println!("PASS 3053/34B5/34B6/34A5/3013/34A6/34C6/3077, region {destination}, HP={}, duplicate and premature packets ignored", restored.hp);
    Ok(())
}
async fn quest_scenario(
    scenario: &str,
    spawn: &CharacterSpawn,
    positions: &[NpcPosition],
    reader: &mut Reader,
    writer: &mut Writer,
) -> Result<(), Box<dyn std::error::Error>> {
    let id: u32 = std::env::var("SR_QUEST_ID")?.parse()?;
    let (giver, monster, turn_in, giver_region, hunt_region, finish_region) = match id {
        1128 => (2019, 1933, 38972, 25255, 25254, 24490),
        1237 => (7514, 5850, 38904, 26702, 27727, 27983),
        _ => panic!("unexpected quest ID"),
    };
    let hunt_region = std::env::var("SR_QUEST_HUNT_REGION")
        .ok().and_then(|region| region.parse().ok()).unwrap_or(hunt_region);
    let check_progress = |progress: &silkroad_protocol::quest::QuestProgress, kills| {
        assert_eq!(progress.id, id);
        let objective = &progress.detail.objectives.as_ref().unwrap().0[0];
        assert_eq!(objective.values, vec![kills]);
        assert_eq!(objective.index, 0);
    };
    let check_marker = |marker: &QuestMapMarker, kind, region| {
        assert_eq!((marker.id, marker.kind, marker.region), (id, kind, region));
        let point_ref = match kind {
            1 => giver,
            2 => monster,
            3 => turn_in,
            _ => unreachable!(),
        };
        assert!(positions.iter().any(|point| point.npc_id == point_ref && point.region == region
            && (point.x.round() as i32, point.y.round() as i32, point.z.round() as i32)
                == (marker.x, marker.y, marker.z)));
    };
    writer.write_packet(FinishLoading).await?;

    if scenario == "quest-hunt" {
        check_progress(&spawn.active_quests[0], 0);
        check_marker(&spawn.quest_markers[0], 2, hunt_region);
        receive::<CharacterFinished>(reader).await;
        writer.write_packet(GmCommand::Invincible).await?;
        assert!(matches!(receive::<GmResponse>(reader).await.result, GmResponseResult::Success(_)));
        if id == 1128 {
            fight_quest_monster(reader, writer, 1934).await?;
            assert_silent(reader, &[QuestProgressUpdate::ID]).await;
        }
        let target = spawn_quest_monster(reader, writer, monster).await?;
        assert_eq!(receive::<RemoveQuestMarker>(reader).await.id, id);
        let linked = receive::<QuestMapMarker>(reader).await;
        check_marker(&linked, 2, hunt_region);
        assert_eq!(linked.npc_uid, Some(target));
        assert_eq!(linked.flags & 2, 2);
        writer.write_packet(PerformAction::Do(DoActionType::Attack {
            target: ActionTarget::Entity(target),
        })).await?;
        let QuestProgressUpdate::Update(progress) = receive::<QuestProgressUpdate>(reader).await else {
            panic!("expected live quest progress");
        };
        check_progress(&progress, 1);
        assert_eq!(receive::<RemoveQuestMarker>(reader).await.id, id);
        check_marker(&receive::<QuestMapMarker>(reader).await, 3, finish_region);
        assert!(receive::<QuestNotice>(reader).await.text_key.ends_with("_07"));
        println!("PASS quest {id} real combat credit and hunt → turn-in marker");
        return Ok(());
    }

    let npc = if matches!(scenario, "quest-finish" | "quest-relog") { turn_in } else { giver };
    let unique_id = receive_quest_npc(reader, npc).await?;
    let talk = NpcTalkRequest { unique_id, option: 2 };
    if scenario == "quest-offer" {
        assert!(spawn.active_quests.is_empty() && spawn.completed_quests.is_empty());
        check_marker(&spawn.quest_markers[0], 1, giver_region);
        assert_eq!(spawn.quest_markers[0].npc_uid, Some(unique_id));
        writer.write_packet(QuestDialogueSelection { selection: 5 }).await?;
        // No quest window is open, so there is nothing to answer.
        assert_silent(reader, &[QuestDialogue::ID, QuestNotice::ID, QuestProgressUpdate::ID]).await;
        writer.write_packet(NpcTalkRequest { unique_id: u32::MAX, option: 2 }).await?;
        writer.write_packet(talk).await?;
        assert_silent(reader, &[QuestDialogue::ID, QuestProgressUpdate::ID]).await;
    }
    writer.write_packet(TargetEntity { unique_id }).await?;
    assert!(matches!(receive::<TargetEntityResponse>(reader).await.result, TargetEntityResult::Success(_)));
    writer.write_packet(talk).await?;
    assert!(matches!(receive::<NpcTalkResponse>(reader).await, NpcTalkResponse::Success { option: 2 }));

    match scenario {
        "quest-offer" => {
            let offer = receive::<QuestDialogue>(reader).await;
            assert_eq!(offer.kind, 4);
            assert!(offer.text_key.ends_with("_01"));
            assert_eq!(offer.choices.unwrap().text_keys.len(), 2);
            writer.write_packet(QuestDialogueSelection { selection: 6 }).await?;
            assert!(receive::<QuestDialogue>(reader).await.text_key.ends_with("_03"));
            writer.write_packet(talk).await?;
            receive::<NpcTalkResponse>(reader).await;
            assert_eq!(receive::<QuestDialogue>(reader).await.kind, 4);
            writer.write_packet(QuestDialogueSelection { selection: 5 }).await?;
            let QuestProgressUpdate::Add(progress) = receive::<QuestProgressUpdate>(reader).await else {
                panic!("expected new quest");
            };
            check_progress(&progress, 0);
            assert_eq!(receive::<RemoveQuestMarker>(reader).await.id, id);
            check_marker(&receive::<QuestMapMarker>(reader).await, 2, hunt_region);
            assert!(receive::<QuestDialogue>(reader).await.text_key.ends_with("_02"));
            writer.write_packet(QuestDialogueSelection { selection: 5 }).await?;
            // The answer to the closing line closes the window.
            assert!(receive::<UnTargetEntityResponse>(reader).await.success);
            assert_silent(reader, &[QuestDialogue::ID, QuestNotice::ID, QuestProgressUpdate::ID, QuestMapMarker::ID]).await;
            println!("PASS quest {id} offer, refusal, forged requests, accept and hunt marker");
        },
        "quest-finish" => {
            check_progress(&spawn.active_quests[0], 1);
            check_marker(&spawn.quest_markers[0], 3, finish_region);
            assert_eq!(spawn.quest_markers[0].npc_uid, Some(unique_id));
            assert_eq!(receive::<QuestDialogue>(reader).await.kind, 4);
            writer.write_packet(QuestDialogueSelection { selection: 5 }).await?;
            assert_eq!(receive::<QuestProgressUpdate>(reader).await, QuestProgressUpdate::Complete(id));
            assert_eq!(receive::<RemoveQuestMarker>(reader).await.id, id);
            assert_eq!(receive::<QuestDialogue>(reader).await.text_key, "SN_TALK_COMMON_END");
            let mut exp_seen = false;
            let mut sp_seen = false;
            timeout(Duration::from_secs(10), async {
                while !exp_seen || !sp_seen {
                    match reader.next_packet().await {
                        Ok(packet) if packet.opcode() == ReceiveExperience::ID => {
                            exp_seen |= packet.into_packet::<ReceiveExperience>().unwrap().experience == 71;
                        },
                        Ok(packet) if packet.opcode() == CharacterPointsUpdate::ID => {
                            sp_seen |= matches!(packet.into_packet::<CharacterPointsUpdate>().unwrap(),
                                CharacterPointsUpdate::SP { amount: 10, .. });
                        },
                        Ok(_) | Err(InStreamError::UnmatchedOpcode(_)) => {},
                        Err(error) => panic!("reading quest reward: {error}"),
                    }
                }
            }).await?;
            writer.write_packet(QuestDialogueSelection { selection: 5 }).await?;
            assert_silent(reader, &[QuestProgressUpdate::ID, ReceiveExperience::ID, QuestMapMarker::ID]).await;
            println!("PASS quest {id} turn-in, marker removal, 71 EXP and 3 SP, replay ignored");
        },
        "quest-relog" => {
            assert_eq!(spawn.completed_quests, vec![id]);
            assert!(spawn.active_quests.is_empty() && spawn.quest_markers.is_empty());
            assert_eq!((spawn.exp, spawn.sp), (83, 10));
            assert_silent(reader, &[QuestProgressUpdate::ID, ReceiveExperience::ID]).await;
            println!("PASS quest {id} relog with one settled reward and no marker");
        },
        "quest-closed" => {
            assert!(spawn.active_quests.is_empty() && spawn.quest_markers.is_empty());
            // The NPC only greets and offers to end the talk.
            let greeting = receive::<QuestDialogue>(reader).await.choices.unwrap().text_keys;
            assert_eq!(greeting, ["SN_TALK_COMMON_EXIT"]);
            assert_silent(reader, &[QuestDialogue::ID, QuestProgressUpdate::ID]).await;
            println!("PASS quest {id} offer and marker suppressed when a required region is unavailable");
        },
        _ => unreachable!(),
    }
    Ok(())
}

async fn collection_scenario(
    scenario: &str,
    spawn: &CharacterSpawn,
    reader: &mut Reader,
    writer: &mut Writer,
) -> Result<(), Box<dyn std::error::Error>> {
    let id: u32 = std::env::var("SR_QUEST_ID")?.parse()?;
    let (npc, item, monster, needed, exp) = match id {
        1135 => (38974, 40083, 1934, 7, 183),
        1245 => (38906, 40195, 5850, 2, 56),
        _ => panic!("unexpected collection quest {id}"),
    };
    let row = spawn.active_quests.iter().find(|quest| quest.id == id);
    let marker = spawn.quest_markers.iter().find(|marker| marker.id == id);
    let bag_has = |reference| {
        spawn.inventory.items.as_ref().is_some_and(|bag| {
            bag.inner.iter().any(|entry| entry.content_data.res_id == reference)
        })
    };
    writer.write_packet(FinishLoading).await?;
    let npc_uid = receive_quest_npc(reader, npc).await?;
    match scenario {
        "quest-collection-inactive" => {
            enable_fixture_invincibility(reader, writer).await?;
            let target = attack_quest_monster(reader, writer, monster).await?;
            assert_eq!(quest_drop_after_kill(reader, target, item).await, None);
            assert!(row.is_none() && !bag_has(item));
        },
        "quest-collection-offer" => {
            assert!(row.is_none() && !bag_has(item));
            assert_eq!(marker.unwrap().kind, 1);
            let offer = open_followup_quest(reader, writer, npc_uid, id).await?;
            assert!(offer.text_key.ends_with("_01"));
            writer.write_packet(QuestDialogueSelection { selection: 5 }).await?;
            let QuestProgressUpdate::Add(progress) = receive::<QuestProgressUpdate>(reader).await else {
                panic!("missing collection quest add");
            };
            check_objectives(&progress, id, &[0]);
            assert_eq!(progress.detail.extra, Some(1));
            receive_marker(reader, id, 2).await;
            assert!(receive::<QuestDialogue>(reader).await.text_key.ends_with("_02"));
            writer.write_packet(QuestDialogueSelection { selection: 1 }).await?;
            // The answer to the closing line closes the window.
            assert!(receive::<UnTargetEntityResponse>(reader).await.success);
        },
        "quest-collection-full" | "quest-collection-partial" | "quest-collection-hunt" => {
            check_objectives(row.unwrap(), id, &[0]);
            assert_eq!(marker.unwrap().kind, 2);
            assert!(!bag_has(item));
            enable_fixture_invincibility(reader, writer).await?;
            if scenario == "quest-collection-hunt" && id == 1135 {
                let wrong = attack_quest_monster(reader, writer, 1933).await?;
                assert_eq!(quest_drop_after_kill(reader, wrong, item).await, None);
            }
            let goal = if scenario == "quest-collection-hunt" { needed } else { 1 };
            let mut picked = 0;
            for _ in 0..(if id == 1135 { goal } else { 20 }) {
                let target = attack_quest_monster(reader, writer, monster).await?;
                let Some(drop_uid) = quest_drop_after_kill(reader, target, item).await else {
                    assert_ne!(id, 1135, "guaranteed ghost quest item missing");
                    continue;
                };
                assert_silent(reader, &[QuestProgressUpdate::ID]).await;
                if scenario == "quest-collection-full" {
                    writer.write_packet(PerformAction::Do(DoActionType::PickupItem {
                        target: ActionTarget::Entity(drop_uid),
                    })).await?;
                    assert!(matches!(receive::<InventoryOperationResult>(reader).await,
                        InventoryOperationResult::Failure(InventoryOperationError::InventoryFull)));
                    writer.write_packet(InventoryOperation { data: InventoryOperationRequest::DropItem { slot: 17 } }).await?;
                    let dropped = receive::<InventoryOperationResult>(reader).await;
                    assert!(matches!(dropped, InventoryOperationResult::Success(_)), "{dropped:?}");
                    tokio::time::sleep(Duration::from_millis(1200)).await;
                }
                writer.write_packet(InventoryOperation { data: InventoryOperationRequest::PickupItem { unique_id: drop_uid } }).await?;
                let picked_up = receive::<InventoryOperationResult>(reader).await;
                assert!(matches!(picked_up, InventoryOperationResult::Success(InventoryOperationResponseData::PickupItem(_))), "{picked_up:?}");
                let QuestProgressUpdate::Update(progress) = receive::<QuestProgressUpdate>(reader).await else {
                    panic!("pickup did not update quest");
                };
                picked += 1;
                check_objectives(&progress, id, &[picked]);
                assert_eq!(progress.detail.extra, Some(if picked == needed { 8 } else { 7 }));
                if picked == goal {
                    break;
                }
            }
            assert_eq!(picked, goal);
            if scenario == "quest-collection-hunt" {
                let marker = receive_marker(reader, id, 3).await;
                assert_eq!(marker.npc_uid, Some(npc_uid));
                assert!(receive::<QuestNotice>(reader).await.text_key.ends_with("_07"));
            }
        },
        "quest-collection-abandon" => {
            assert!(bag_has(item));
            check_objectives(row.unwrap(), id, &[1]);
            assert_eq!(row.unwrap().detail.extra, Some(7));
            writer.write_packet(AbandonQuest { id }).await?;
            assert_eq!(receive::<AbandonQuestResult>(reader).await, AbandonQuestResult::Success(id));
            assert_eq!(receive::<QuestProgressUpdate>(reader).await, QuestProgressUpdate::Remove(id));
            assert!(matches!(receive::<InventoryOperationResult>(reader).await,
                InventoryOperationResult::Success(InventoryOperationResponseData::RemovedByServer { .. })));
            receive_marker(reader, id, 1).await;
        },
        "quest-collection-finish" => {
            assert!(bag_has(item) && !bag_has(38989));
            check_objectives(row.unwrap(), id, &[needed]);
            assert_eq!(row.unwrap().detail.extra, Some(8));
            assert_eq!(marker.unwrap().kind, 3);
            let page = open_followup_quest(reader, writer, npc_uid, id).await?;
            assert!(page.text_key.ends_with("_05"));
            writer.write_packet(QuestDialogueSelection { selection: 5 }).await?;
            assert!(matches!(receive::<InventoryOperationResult>(reader).await,
                InventoryOperationResult::Success(InventoryOperationResponseData::RemovedByServer { .. })));
            assert!(matches!(receive::<InventoryOperationResult>(reader).await,
                InventoryOperationResult::Success(InventoryOperationResponseData::PickupItem(_))));
            assert_eq!(receive::<QuestProgressUpdate>(reader).await, QuestProgressUpdate::Complete(id));
            assert_eq!(receive::<ReceiveExperience>(reader).await.experience, exp);
            writer.write_packet(QuestDialogueSelection { selection: 5 }).await?;
            assert_silent(reader, &[InventoryOperationResult::ID, QuestProgressUpdate::ID, ReceiveExperience::ID]).await;
        },
        "quest-collection-relog" => {
            assert!(row.is_none() && marker.is_none() && spawn.completed_quests.contains(&id));
            assert!(!bag_has(item) && bag_has(38989));
            assert_eq!((spawn.exp, spawn.sp), (12 + exp, 7));
            writer.write_packet(AbandonQuest { id }).await?;
            assert_eq!(receive::<AbandonQuestResult>(reader).await, AbandonQuestResult::Failure(4));
        },
        _ => unreachable!("unexpected scenario {scenario}"),
    }
    println!("PASS quest {id} {scenario}");
    Ok(())
}

async fn enable_fixture_invincibility(reader: &mut Reader, writer: &mut Writer) -> Result<(), Box<dyn std::error::Error>> {
    writer.write_packet(GmCommand::Invincible).await?;
    assert!(matches!(receive::<GmResponse>(reader).await.result, GmResponseResult::Success(_)));
    Ok(())
}

async fn quest_drop_after_kill(reader: &mut Reader, monster: u32, item: u32) -> Option<u32> {
    let mut found = None;
    let mut deadline = tokio::time::Instant::now() + Duration::from_secs(45);
    let mut dead = false;
    loop {
        match tokio::time::timeout_at(deadline, reader.next_packet()).await {
            Ok(Ok(packet)) if packet.opcode() == EntityUpdateState::ID => {
                let state = packet.into_packet::<EntityUpdateState>().unwrap();
                if state.unique_id == monster && matches!(state.update, UpdatedState::Life(AliveState::Dead)) {
                    dead = true;
                    deadline = tokio::time::Instant::now() + Duration::from_secs(1);
                }
            },
            Ok(Ok(packet)) if packet.opcode() == GroupEntitySpawnData::ID => {
                for entry in packet.into_packet::<GroupEntitySpawnData>().unwrap().content {
                    if let GroupSpawnDataContent::Spawn {
                        data: EntityTypeSpawnData::ConsumableItem { ref_id, unique_id, .. },
                    } = entry {
                        if ref_id == item {
                            found = Some(unique_id);
                        }
                    }
                }
            },
            Ok(Ok(_) | Err(InStreamError::UnmatchedOpcode(_))) => {},
            Ok(Err(error)) => panic!("reading collection drop {item}: {error}"),
            Err(_) if dead => return found,
            Err(_) => panic!("monster UID {monster} did not die"),
        }
        if dead && found.is_some() {
            return found;
        }
    }
}

async fn followup_quest_scenario(
    scenario: &str,
    spawn: &CharacterSpawn,
    positions: &[NpcPosition],
    reader: &mut Reader,
    writer: &mut Writer,
) -> Result<(), Box<dyn std::error::Error>> {
    let id: u32 = std::env::var("SR_QUEST_ID")?.parse()?;
    let (npc, region, targets, required, reward_exp, reward_sp): (_, _, &[u32], &[u32], _, _) = match id {
        1129 => (38972, 24490, &[1934, 1935], &[3, 4], 367, 3),
        1238 => (38904, 27983, &[5851], &[3], 113, 2),
        _ => panic!("unexpected follow-up quest ID {id}"),
    };
    let active = spawn.active_quests.iter().find(|quest| quest.id == id);
    let snapshot_marker = spawn.quest_markers.iter().find(|marker| marker.id == id);
    let check_marker = |marker: &QuestMapMarker, kind, reference| {
        assert_eq!((marker.id, marker.kind, marker.region), (id, kind, region));
        assert!(positions.iter().any(|point| point.npc_id == reference && point.region == region
            && (point.x.round() as i32, point.y.round() as i32, point.z.round() as i32)
                == (marker.x, marker.y, marker.z)));
    };
    writer.write_packet(FinishLoading).await?;
    let unique_id = receive_quest_npc(reader, npc).await?;

    if id == 1129 {
        let prior = spawn.active_quests.iter().find(|quest| quest.id == 1128).unwrap();
        check_objectives(prior, 1128, &[1]);
    }

    match scenario {
        "quest-follow-offer" => {
            assert!(active.is_none() && !spawn.completed_quests.contains(&id));
            let marker = snapshot_marker.unwrap();
            check_marker(marker, 1, npc);
            assert_eq!(marker.npc_uid, Some(unique_id));
            let offer = open_followup_quest(reader, writer, unique_id, id).await?;
            assert!(offer.text_key.ends_with("_01"));
            writer.write_packet(QuestDialogueSelection { selection: 5 }).await?;
            let QuestProgressUpdate::Add(progress) = receive::<QuestProgressUpdate>(reader).await else {
                panic!("expected a fresh quest");
            };
            check_objectives(&progress, id, &vec![0; targets.len()]);
            let marker = receive_marker(reader, id, 2).await;
            check_marker(&marker, 2, targets[0]);
            assert!(receive::<QuestDialogue>(reader).await.text_key.ends_with("_02"));
        },
        "quest-follow-partial" | "quest-follow-hunt" => {
            let mut counts = vec![0; targets.len()];
            check_objectives(active.unwrap(), id, &counts);
            check_marker(snapshot_marker.unwrap(), 2, targets[0]);
            writer.write_packet(GmCommand::Invincible).await?;
            assert!(matches!(receive::<GmResponse>(reader).await.result, GmResponseResult::Success(_)));

            if scenario == "quest-follow-partial" {
                let index = targets.len() - 1;
                counts[index] = 1;
                credit_followup_kill(reader, writer, id, targets[index], &counts).await?;
            } else {
                for (index, &target) in targets.iter().enumerate() {
                    for count in 1..=required[index] {
                        counts[index] = count;
                        credit_followup_kill(reader, writer, id, target, &counts).await?;
                    }
                    if let Some(&next) = targets.get(index + 1) {
                        let marker = receive_marker(reader, id, 2).await;
                        check_marker(&marker, 2, next);
                        let extra = attack_quest_monster(reader, writer, target).await?;
                        receive_life_for(reader, extra, AliveState::Dead, Duration::from_secs(45)).await;
                        assert_silent(reader, &[QuestProgressUpdate::ID]).await;
                    }
                }
                let marker = receive_marker(reader, id, 3).await;
                check_marker(&marker, 3, npc);
                assert_eq!(marker.npc_uid, Some(unique_id));
                assert!(receive::<QuestNotice>(reader).await.text_key.ends_with("_06"));
            }
        },
        "quest-follow-abandon" => {
            let mut counts = vec![0; targets.len()];
            *counts.last_mut().unwrap() = 1;
            check_objectives(active.unwrap(), id, &counts);
            check_marker(snapshot_marker.unwrap(), 2, targets[0]);
            writer.write_packet(AbandonQuest { id: u32::MAX }).await?;
            assert_eq!(receive::<AbandonQuestResult>(reader).await, AbandonQuestResult::Failure(4));
            writer.write_packet(AbandonQuest { id }).await?;
            assert_eq!(receive::<AbandonQuestResult>(reader).await, AbandonQuestResult::Success(id));
            assert_eq!(receive::<QuestProgressUpdate>(reader).await, QuestProgressUpdate::Remove(id));
            check_marker(&receive_marker(reader, id, 1).await, 1, npc);
            writer.write_packet(AbandonQuest { id }).await?;
            assert_eq!(receive::<AbandonQuestResult>(reader).await, AbandonQuestResult::Failure(4));
        },
        "quest-follow-finish" => {
            check_objectives(active.unwrap(), id, required);
            check_marker(snapshot_marker.unwrap(), 3, npc);
            let offer = open_followup_quest(reader, writer, unique_id, id).await?;
            assert!(offer.text_key.ends_with("_05"));
            writer.write_packet(QuestDialogueSelection { selection: 5 }).await?;
            assert_eq!(receive::<QuestProgressUpdate>(reader).await, QuestProgressUpdate::Complete(id));
            assert_eq!(receive::<RemoveQuestMarker>(reader).await.id, id);
            assert_eq!(receive::<QuestDialogue>(reader).await.text_key, "SN_TALK_COMMON_END");
            assert_eq!(receive::<ReceiveExperience>(reader).await.experience, reward_exp);
            writer.write_packet(QuestDialogueSelection { selection: 5 }).await?;
            assert_silent(reader, &[QuestProgressUpdate::ID, ReceiveExperience::ID]).await;
        },
        "quest-follow-relog" => {
            assert!(spawn.completed_quests.contains(&id));
            assert!(active.is_none() && snapshot_marker.is_none());
            assert_eq!((spawn.exp, spawn.sp), (12 + reward_exp, 7 + reward_sp));
            writer.write_packet(AbandonQuest { id }).await?;
            assert_eq!(receive::<AbandonQuestResult>(reader).await, AbandonQuestResult::Failure(4));
        },
        _ => unreachable!("unexpected scenario {scenario}"),
    }
    println!("PASS quest {id} {scenario}");
    Ok(())
}

async fn open_followup_quest(
    reader: &mut Reader,
    writer: &mut Writer,
    unique_id: u32,
    id: u32,
) -> Result<QuestDialogue, Box<dyn std::error::Error>> {
    writer.write_packet(TargetEntity { unique_id }).await?;
    assert!(matches!(receive::<TargetEntityResponse>(reader).await.result, TargetEntityResult::Success(_)));
    writer.write_packet(NpcTalkRequest { unique_id, option: 2 }).await?;
    assert!(matches!(receive::<NpcTalkResponse>(reader).await, NpcTalkResponse::Success { option: 2 }));
    let mut page = receive::<QuestDialogue>(reader).await;
    if id == 1129 {
        assert_eq!(page.text_key, "SN_NPC_LEVEL_CH_SOLDIER_01_QS");
        let choices = page.choices.unwrap().text_keys;
        let choice = choices.iter().position(|key| key.contains("QNO_N_CH_002")).expect("quest 1129 is offered");
        assert!(choices.iter().any(|key| key.contains("QNO_N_CH_001")));
        writer.write_packet(QuestDialogueSelection { selection: 5 + choice as u8 }).await?;
        page = receive::<QuestDialogue>(reader).await;
    }
    assert_eq!(page.kind, 4);
    Ok(page)
}

fn check_objectives(progress: &QuestProgress, id: u32, counts: &[u32]) {
    assert_eq!(progress.id, id);
    let objectives = &progress.detail.objectives.as_ref().unwrap().0;
    assert_eq!(objectives.len(), counts.len());
    for (index, (objective, count)) in objectives.iter().zip(counts).enumerate() {
        assert_eq!(usize::from(objective.index), index);
        assert_eq!(objective.values, [*count]);
    }
}

async fn receive_marker(reader: &mut Reader, id: u32, kind: u8) -> QuestMapMarker {
    timeout(Duration::from_secs(10), async {
        loop {
            let marker = receive::<QuestMapMarker>(reader).await;
            if marker.id == id && marker.kind == kind {
                return marker;
            }
        }
    }).await.unwrap_or_else(|_| panic!("quest {id} did not emit marker kind {kind}"))
}

async fn credit_followup_kill(
    reader: &mut Reader,
    writer: &mut Writer,
    id: u32,
    monster: u32,
    counts: &[u32],
) -> Result<(), Box<dyn std::error::Error>> {
    attack_quest_monster(reader, writer, monster).await?;
    let packet = receive_for::<QuestProgressUpdate>(reader, Duration::from_secs(45)).await;
    let QuestProgressUpdate::Update(progress) = packet else {
        panic!("expected live progress from monster {monster}");
    };
    check_objectives(&progress, id, counts);
    Ok(())
}

async fn receive_quest_npc(reader: &mut Reader, npc: u32) -> Result<u32, tokio::time::error::Elapsed> {
    timeout(Duration::from_secs(10), async {
        let mut loaded = false;
        let mut found = None;
        loop {
            match reader.next_packet().await {
                Ok(packet) if packet.opcode() == CharacterFinished::ID => loaded = true,
                Ok(packet) if packet.opcode() == GroupEntitySpawnData::ID => {
                    for entry in packet.into_packet::<GroupEntitySpawnData>().unwrap().content {
                        if let GroupSpawnDataContent::Spawn {
                            data: EntityTypeSpawnData::NPC { ref_id, unique_id, .. },
                        } = entry {
                            if ref_id == npc {
                                found = Some(unique_id);
                            }
                        }
                    }
                },
                Ok(_) | Err(InStreamError::UnmatchedOpcode(_)) => {},
                Err(error) => panic!("reading quest NPC spawn: {error}"),
            }
            if let (true, Some(uid)) = (loaded, found) {
                return uid;
            }
        }
    }).await
}

async fn spawn_quest_monster(reader: &mut Reader, writer: &mut Writer, monster: u32) -> Result<u32, Box<dyn std::error::Error>> {
    writer.write_packet(GmCommand::SpawnMonster { ref_id: monster, amount: 1, rarity: Default::default() }).await?;
    assert!(matches!(receive::<GmResponse>(reader).await.result, GmResponseResult::Success(_)));
    Ok(timeout(Duration::from_secs(10), async {
        loop {
            for entry in receive::<GroupEntitySpawnData>(reader).await.content {
                if let GroupSpawnDataContent::Spawn {
                    data: EntityTypeSpawnData::Monster { ref_id, unique_id, .. },
                } = entry {
                    if ref_id == monster {
                        return unique_id;
                    }
                }
            }
        }
    }).await?)
}

async fn attack_quest_monster(reader: &mut Reader, writer: &mut Writer, monster: u32) -> Result<u32, Box<dyn std::error::Error>> {
    let unique_id = spawn_quest_monster(reader, writer, monster).await?;
    writer.write_packet(PerformAction::Do(DoActionType::Attack {
        target: ActionTarget::Entity(unique_id),
    })).await?;
    Ok(unique_id)
}

async fn fight_quest_monster(reader: &mut Reader, writer: &mut Writer, monster: u32) -> Result<(), Box<dyn std::error::Error>> {
    let unique_id = attack_quest_monster(reader, writer, monster).await?;
    receive_life(reader, unique_id, AliveState::Dead).await;
    Ok(())
}

/// Prints what the server sends while the character attacks one monster.
async fn watch_fight(spawn: &CharacterSpawn, reader: &mut Reader, writer: &mut Writer) -> Result<(), Box<dyn std::error::Error>> {
    let monster: u32 = std::env::var("SR_FIGHT_MONSTER")?.parse()?;
    println!("character uid {} hp {}", spawn.unique_id, spawn.hp);
    writer.write_packet(FinishLoading).await?;
    receive::<CharacterFinished>(reader).await;
    enable_fixture_invincibility(reader, writer).await?;
    let target = attack_quest_monster(reader, writer, monster).await?;
    println!("monster uid {target}");
    let start = std::time::Instant::now();
    let mut ping = Duration::from_secs(5);
    while start.elapsed() < Duration::from_secs(40) {
        if start.elapsed() > ping {
            writer.write_packet(KeepAlive).await?;
            ping += Duration::from_secs(5);
        }
        let Ok(packet) = timeout(Duration::from_secs(1), reader.next_packet()).await else { continue };
        let packet = match packet {
            Ok(packet) => packet,
            Err(InStreamError::UnmatchedOpcode(opcode)) => { println!("{:.1?} {opcode:04x}", start.elapsed()); continue },
            Err(error) => { println!("{:.1?} {error}", start.elapsed()); return Ok(()) },
        };
        let text = match packet.opcode() {
            PerformActionUpdate::ID => format!("{:?}", packet.into_packet::<PerformActionUpdate>().unwrap()),
            PerformActionResponse::ID => format!("{:?}", packet.into_packet::<PerformActionResponse>().unwrap()),
            EntityUpdateState::ID => format!("{:?}", packet.into_packet::<EntityUpdateState>().unwrap()),
            ReceiveExperience::ID => format!("{:?}", packet.into_packet::<ReceiveExperience>().unwrap()),
            opcode => format!("{opcode:04x}"),
        };
        println!("{:.1?} {text}", start.elapsed());
        if text.contains(&target.to_string()) && text.contains("Dead") { println!("PASS the monster died"); return Ok(()) }
    }
    Err("the monster did not die".into())
}
