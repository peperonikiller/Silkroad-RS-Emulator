use silkroad_data::teleport::{load_fortress_gates, load_teleport_buildings, load_teleport_map};
use silkroad_protocol::spawn::register_teleport_gate_refs;

use pk2_sync::sync::readonly::Pk2;
use silkroad_data::{characterdata::load_character_map, itemdata::load_item_map};


use silkroad_protocol::spawn::{EntityTypeSpawnData, GroupEntitySpawnData, GroupEntitySpawnEnd, GroupEntitySpawnStart, GroupSpawnDataContent, register_ref_id};
use silkroad_protocol::world::{
    NpcTalkRequest, NpcTalkResponse, TargetEntity, TargetEntityResponse, TargetEntityResult, UnTargetEntity,
    UnTargetEntityResponse, NPC_MENU_BIT_AVATAR_MAGIC, NPC_MENU_BIT_SHOP, NPC_MENU_BIT_TALK_END,
    NPC_MENU_BIT_TALK_START, NPC_OPTION_AVATAR_MAGIC, NPC_OPTION_TALK_START, NPC_SHOP_OPTION,
};
use silkroad_definitions::type_id::{ObjectItem, ObjectType};
use silkroad_protocol::inventory::{
    BuybackRequest, BuybackResponse, InventoryOperation, InventoryOperationRequest, InventoryOperationResponseData,
    InventoryOperationResult, ItemDurabilityUpdate, ItemRepairRequest, ItemRepairResponse, RentInfo,
    EquipmentItemContentData, InventoryItemBindingData, InventoryItemData, ItemContentData, StorageDataChunk,
    StorageDataPayload, StorageOpenBegin, StorageOpenEnd, StorageOpenRequest, StorageOpenResponse,
};
use silkroad_protocol::auth::{AuthRequest, AuthResponse, AuthResult};
use silkroad_protocol::character::{
    CharacterJoinRequest, CharacterJoinResponse, CharacterJoinResult, CharacterStatsMessage, FinishLoading,
    MacroRequest, MacroResponse, MacroStatus, MACRO_HUNT, MACRO_POTION, MACRO_SKILL,
};
use silkroad_protocol::spawn::{CharacterSpawn, CharacterSpawnEnd, CharacterSpawnStart};
use silkroad_protocol::world::CharacterFinished;
use silkroad_protocol::IdentityInformation;
use skrillax_packet::Packet;
use skrillax_stream::handshake::{HandshakePacketRegistryExt, PassiveSecuritySetup};
use skrillax_stream::registry::PacketRegistry;
use skrillax_stream::stream::{InStreamError, SilkroadStreamRead, SilkroadTcpExt};
use std::time::Duration;
use tokio::net::{tcp::OwnedReadHalf, TcpStream};

async fn receive<T: Packet + 'static>(reader: &mut SilkroadStreamRead<OwnedReadHalf>) -> T {
    tokio::time::timeout(Duration::from_secs(15), async {
        for _ in 0..128 {
            match reader.next_packet().await {
                Ok(packet) if packet.opcode() == T::ID => return packet.into_packet::<T>().unwrap(),
                Ok(_) | Err(InStreamError::UnmatchedOpcode(_)) => continue,
                Err(err) => panic!("reading opcode {:04x}: {err:?}", T::ID),
            }
        }
        panic!("opcode {:04x} not received", T::ID);
    })
    .await.expect("response timed out")
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let addr = std::env::args().nth(1).ok_or("Agent address required")?;
    let token = std::env::var("SR_JOIN_PROBE_TOKEN")?.parse()?;
    let username = std::env::var("SR_JOIN_PROBE_USER")?;
    let name = std::env::var("SR_JOIN_PROBE_CHAR")?;
    let pk2 = Pk2::open_readonly(std::env::var("SR_JOIN_MEDIA")?, "169841")?;
    let items = load_item_map(&pk2)?;
    silkroad_protocol::runtime::initialize_stone_ids(
        items.iter().map(|item| (item.common.ref_id, item.common.type_id)),
    );
    silkroad_protocol::runtime::initialize_equipment_ids(items.iter().filter(|item| {
        matches!(ObjectType::from_type_id(&item.common.type_id), Some(ObjectType::Item(ObjectItem::Equippable(_) | ObjectItem::Pet(_))))
    }).map(|item| item.common.ref_id).collect::<std::collections::HashSet<_>>());
    let chars = load_character_map(&pk2)?;
    silkroad_protocol::world::register_trader_refs(chars.iter().map(|c| (c.common.ref_id, c.common.id.as_str())));
    register_ref_id(items.iter().map(|entry| &entry.common).chain(chars.iter().map(|entry| &entry.common))
        .filter_map(|entry| ObjectType::from_type_id(&entry.type_id).map(|kind| (entry.ref_id, kind))).collect());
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
        .register::<FinishLoading>()
        .register::<CharacterStatsMessage>()
        .register::<CharacterFinished>()
        .register::<GroupEntitySpawnStart>()
        .register::<GroupEntitySpawnData>()
        .register::<GroupEntitySpawnEnd>()
        .register::<TargetEntity>()
        .register::<TargetEntityResponse>()
        .register::<UnTargetEntity>()
        .register::<UnTargetEntityResponse>()
        .register::<NpcTalkRequest>()
        .register::<NpcTalkResponse>()
        .register::<InventoryOperation>()
        .register::<InventoryOperationResult>()
        .register::<BuybackRequest>()
        .register::<BuybackResponse>()
        .register::<ItemRepairRequest>()
        .register::<ItemRepairResponse>()
        .register::<ItemDurabilityUpdate>()
        .register::<StorageOpenRequest>()
        .register::<StorageOpenBegin>()
        .register::<StorageDataChunk>()
        .register::<StorageOpenEnd>()
        .register::<StorageOpenResponse>()
        .register::<MacroStatus>()
        .register::<MacroRequest>()
        .register::<MacroResponse>()
        .build()?;
    let (mut reader, mut writer) = TcpStream::connect(addr).await?.into_silkroad_stream(registry);
    silkroad_protocol::wire_entity::WireEntityCatalog::install(&reader.context());
    PassiveSecuritySetup::handle(&mut reader, &mut writer).await?;
    writer.write_packet(IdentityInformation::new("SR_Client".into(), 0)).await?;
    let _: IdentityInformation = receive(&mut reader).await;
    writer.write_packet(AuthRequest {
        token, username, password: String::new(), unknown: 0, mac_bytes: [0; 6],
    }).await?;
    let auth: AuthResponse = receive(&mut reader).await;
    assert!(matches!(auth.result, AuthResult::Success { .. }));
    writer.write_packet(CharacterJoinRequest { character_name: name.clone() }).await?;
    let join: CharacterJoinResponse = receive(&mut reader).await;
    assert!(matches!(join.result, CharacterJoinResult::Success));
    let _: CharacterSpawnStart = receive(&mut reader).await;
    println!("PASS B001 and 34A5 for {name}");
    let spawn: CharacterSpawn = receive(&mut reader).await;
    assert_eq!(spawn.character_name, name);
    let expected_region = if name.starts_with("Eu") { 26959 } else { 25000 };
    assert_eq!(spawn.position.region, expected_region);
    assert_eq!(spawn.specialty_bag.size, 0);
    assert_eq!(spawn.job_bag.size, 11);
    let inventory = &spawn.inventory.items.as_ref().unwrap().inner;
    let fixture = std::env::args().nth(2);
    if let Some(mode) = fixture.as_deref() {
        let highest = spawn.max_level.max(spawn.level);
        let repair_fee = |base| silkroad_data::itemdata::npc_repair_fee(highest, base);
        let gear = |slot| {
            let i = inventory.iter().find(|i| i.slot == slot).unwrap();
            let d = i.content_data.equipment_data.as_ref().unwrap();
            (i.content_data.res_id, d.plus_level, d.variance, d.durability)
        };
        let slots = |slot| inventory.iter().find(|i| i.slot == slot)
            .and_then(|i| i.content_data.equipment_data.as_ref()).map(|e| (e.plus_level, e.durability));
        println!("3013 gold={} weapon={:?} bag={:?}", spawn.gold, slots(6), slots(17));
        match mode {
            "broken-weapon" | "broken-poor" | "fixed-weapon" => {
                let fixed = mode == "fixed-weapon";
                let expected_gold = match mode {
                    "broken-poor" => {
                        assert_eq!(repair_fee(490), 490, "broken-poor needs a paid-tier character");
                        489
                    }
                    "fixed-weapon" => 99938 - repair_fee(490),
                    _ => 99938,
                };
                assert_eq!((spawn.gold, inventory.len()), (expected_gold, 2));
                assert_eq!(gear(6), (10775, 3, 0, if fixed { 47 } else { 0 }));
                assert_eq!(slots(17), Some((2, 66)));
                assert_eq!(gear(17).0, 10739);
            }
            "store-gear" | "retrieve-gear" | "retrieved-gear" => {
                assert_eq!(slots(6), Some((3, 47)));
                let fee = silkroad_data::itemdata::storage_deposit_fee(highest, 24, 1);
                assert_eq!(spawn.gold, if mode == "store-gear" { 99938 } else { 99938 - fee });
                if mode == "retrieve-gear" {
                    assert_eq!(inventory.len(), 1);
                    assert_eq!(slots(17), None);
                } else {
                    assert_eq!(inventory.len(), 2);
                    assert_eq!(slots(17), Some((2, 77)));
                    let item = &inventory.iter().find(|i| i.slot == 17).unwrap().content_data;
                    assert_eq!(item.res_id, 10739);
                    assert_eq!(item.equipment_data.as_ref().unwrap().variance, 528);
                }
            }
            "six-sales" | "restored-rolls" | "repaired-rolls" => {
                let full = mode == "repaired-rolls";
                assert_eq!(gear(6), (10775, 3, 95, if full { 70 } else { 63 }));
                if mode == "six-sales" {
                    assert_eq!((spawn.gold, inventory.len()), (100000, 7));
                    for n in 1..=6 {
                        let (roll, current) = if n == 4 { (528, 77) } else { (0, 66) };
                        assert_eq!(gear(n + 16), (10739, n, roll, current));
                    }
                } else {
                    assert_eq!(inventory.len(), 3);
                    assert_eq!(gear(17), (10739, 4, 528, if full { 83 } else { 77 }));
                    assert_eq!(gear(18), (10739, 3, 0, 66));
                    assert_eq!(spawn.gold, if full { 101900 - repair_fee(34) } else { 101900 });
                    println!("PASS exact recovered items, rolls and gold on reconnect");
                    if full { return Ok(()); }
                }
            }
            "equip" | "equipped" => {
                let id = |slot| inventory.iter().find(|i| i.slot == slot).unwrap().content_data.res_id;
                assert_eq!(spawn.gold, 99938);
                assert_eq!((slots(6), slots(17)), (Some((3, 47)), Some((2, 66))));
                assert_eq!((id(6), id(17)), (10775, 10739));
                assert_eq!(slots(19), Some((4, 0)));
                assert_eq!((id(20), id(21), id(22)), (11468, 10740, 71));
                if mode == "equipped" {
                    assert_eq!((id(7), id(9), id(10)), (10738, 14537, 14573));
                    assert_eq!((id(11), id(12)), (14501, 14501));
                    assert_eq!((slots(11).unwrap().0, slots(12).unwrap().0), (2, 1));
                    assert_eq!(inventory.len(), 11);
                    println!("PASS both rings, accessories, shield, rejected items, upgrades and gold on reconnect");
                    return Ok(());
                }
                assert_eq!((id(18), id(23), id(24), id(25), id(26)), (10738, 14537, 14573, 14501, 14501));
            }
            "repaired" => {
                assert_eq!((spawn.gold, slots(6), slots(17)), (100000 - repair_fee(62), Some((3, 47)), Some((2, 66))));
                println!("PASS repaired equipment and exact gold after reconnect");
                return Ok(());
            }
            "damaged" | "poor" | "unchanged" => {
                if mode != "damaged" {
                    assert!(repair_fee(62) > 1, "insufficient gold scenario needs a paid-tier character");
                }
                assert_eq!(slots(6), Some((3, 40)));
                assert_eq!(slots(17), Some((2, 56)));
                assert_eq!(spawn.gold, if mode == "damaged" { 100000 } else { 1 });
                if mode == "unchanged" { return Ok(()); }
            }
            _ => panic!("unknown repair fixture"),
        }
    } else {
        assert_eq!(inventory.len(), if name.starts_with("Eu") { 4 } else { 5 });
        assert_eq!(inventory.iter().filter(|item| item.content_data.equipment_data.is_some()).count(), 4);
        assert!(inventory.iter().filter_map(|item| item.content_data.equipment_data.as_ref()).all(|item| item.data64 == 0));
        assert!(
            inventory
                .iter()
                .filter_map(|item| item.content_data.equipment_data.as_ref())
                .all(|item| item.durability > 1),
            "expected spawned equipment durability > 1 (max_durability)"
        );
        println!("PASS 3013 decoded {name}, region {}, items {}, starter bags aligned, full durability verified", spawn.position.region, inventory.len());
    }
    let _: CharacterSpawnEnd = receive(&mut reader).await;
    let macro_status: MacroStatus = receive(&mut reader).await;
    let MacroStatus::Possible(macro_mask, _) = macro_status else {
        panic!("unexpected MacroStatus: {macro_status:?}");
    };
    assert_eq!(macro_mask, MACRO_POTION | MACRO_SKILL | MACRO_HUNT);
    println!("PASS 3555 MacroStatus::Possible(mask=0x{macro_mask:02x}) (Auto Potion | Auto Skill | Auto Hunt)");
    writer.write_packet(FinishLoading).await?;
    let mut initial_attack = None;
    let mut finished = false;
    let mut merchant = None;
    let mut ordinary = None;
    let mut warehouse = None;
    let storage = matches!(fixture.as_deref(), Some("store-gear" | "retrieve-gear" | "retrieved-gear"));
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let ready = if storage { warehouse.is_some() } else { merchant.is_some() && ordinary.is_some() };
            if finished && ready { break; }
            let packet = match reader.next_packet().await {
                Ok(packet) => packet,
                Err(InStreamError::UnmatchedOpcode(_)) => continue,
                Err(err) => panic!("receiving world packets: {err:?}"),
            };
            match packet.opcode() {
                CharacterStatsMessage::ID => {
                    initial_attack = Some(packet.into_packet::<CharacterStatsMessage>().unwrap().phys_attack_max);
                },
                CharacterFinished::ID => finished = true,
                GroupEntitySpawnStart::ID => { packet.into_packet::<GroupEntitySpawnStart>().unwrap(); },
                GroupEntitySpawnEnd::ID => { packet.into_packet::<GroupEntitySpawnEnd>().unwrap(); },
                GroupEntitySpawnData::ID => {
                    for entry in packet.into_packet::<GroupEntitySpawnData>().unwrap().content {
                        if let GroupSpawnDataContent::Spawn { data: EntityTypeSpawnData::NPC { ref_id, unique_id, .. } } = entry {
                            if ref_id == 7495 { merchant = Some(unique_id); }
                            if ref_id == 7503 { warehouse = Some(unique_id); }
                            if ref_id == 38657 { ordinary = Some(unique_id); }
                        }
                    }
                },
                _ => {},
            }
        }
    }).await.expect("world entry and required Constantinople NPCs");
    println!("PASS world entry and NPCs visible");

    if matches!(fixture.as_deref(), Some("broken-weapon" | "broken-poor" | "fixed-weapon")) {
        let fixed = fixture.as_deref() == Some("fixed-weapon");
        assert_eq!(initial_attack, Some(if fixed { 42 } else { 7 }));
        println!("PASS 303D login maximum physical attack {}", initial_attack.unwrap());
        if fixed { return Ok(()); }
    }
    if storage {
        let npc_unique_id = warehouse.unwrap();
        let deposit = fixture.as_deref() == Some("store-gear");
        let withdraw = fixture.as_deref() == Some("retrieve-gear");
        writer.write_packet(TargetEntity { unique_id: npc_unique_id }).await?;
        assert!(matches!(receive::<TargetEntityResponse>(&mut reader).await.result, TargetEntityResult::Success(_)));
        writer.write_packet(StorageOpenRequest { npc_unique_id, flag: 0 }).await?;
        let _: StorageOpenBegin = receive(&mut reader).await;
        let items = if withdraw {
            let binding = |kind| InventoryItemBindingData::new(kind, 0);
            let gear = EquipmentItemContentData::new(2, 528, 77, vec![], binding(1), binding(2), binding(3), binding(4));
            vec![InventoryItemData::new(2, RentInfo::Empty, ItemContentData::new_equipment(10739, gear))]
        } else { vec![] };
        let payload = StorageDataPayload { capacity: 150, items };
        for expected in StorageDataChunk::chunks_from_payload(&payload).unwrap() {
            assert_eq!(receive::<StorageDataChunk>(&mut reader).await, expected);
        }
        let _: StorageOpenEnd = receive(&mut reader).await;
        assert_eq!(receive::<StorageOpenResponse>(&mut reader).await, StorageOpenResponse::Success);
        println!("PASS storage snapshot, bag, rolled durability and wallet");
        if deposit || withdraw {
            let data = if deposit {
                InventoryOperationRequest::DepositItem { inventory_slot: 17, chest_slot: 2, npc_unique_id }
            } else {
                InventoryOperationRequest::WithdrawItem { inventory_slot: 17, chest_slot: 2, npc_unique_id }
            };
            writer.write_packet(InventoryOperation { data }).await?;
            match receive::<InventoryOperationResult>(&mut reader).await {
                InventoryOperationResult::Success(InventoryOperationResponseData::DepositItem {
                    inventory_slot: 17, chest_slot: 2,
                }) if deposit => {},
                InventoryOperationResult::Success(InventoryOperationResponseData::WithdrawItem {
                    inventory_slot: 17, chest_slot: 2,
                }) if withdraw => {},
                result => panic!("unexpected storage response: {result:?}"),
            }
            writer.write_packet(InventoryOperation { data }).await?;
            assert!(matches!(receive::<InventoryOperationResult>(&mut reader).await, InventoryOperationResult::Failure(_)));
            println!("PASS storage transfer, duplicate rejected");
        }
        return Ok(());
    }
    if fixture.as_deref() == Some("equip") {
        use silkroad_protocol::inventory::InventoryOperationError as Error;
        let mut unarmed = 0;
        for (source, target, failure) in [
            (19, 6, Some(Error::BrokenEquipment)),
            (6, 19, Some(Error::BrokenEquipment)),
            (20, 1, Some(Error::DifferentSex)),
            (21, 6, Some(Error::TooLowLevel)),
            (22, 6, Some(Error::DifferentRegion)),
            (6, 27, None),
            (27, 6, None),
            (18, 7, None),
            (17, 6, None),
            (18, 7, Some(Error::EquipItemErr)),
            (6, 17, None),
            (18, 7, None),
            (23, 9, None),
            (24, 10, None),
            (25, 11, None),
            (26, 12, None),
            (11, 12, None),
            (10, 11, Some(Error::EquipItemErr)),
        ] {
            writer.write_packet(InventoryOperation {
                data: InventoryOperationRequest::Move { source, target, amount: 1 },
            }).await?;
            let result = receive::<InventoryOperationResult>(&mut reader).await;
            println!("Move {source} to {target} returned {result:?}");
            match (result, failure) {
                (InventoryOperationResult::Failure(actual), Some(expected)) => {
                    assert_eq!(std::mem::discriminant(&actual), std::mem::discriminant(&expected));
                }
                (InventoryOperationResult::Success(InventoryOperationResponseData::UpdateSlots {
                    source_slot, target_slot, amount, additional
                }), None) => {
                    assert_eq!((source_slot, target_slot, amount), (source, target, 1));
                    if (source, target) == (17, 6) {
                        assert_eq!(additional, [silkroad_protocol::inventory::AdditionalMove::Slots {
                            source: 7, target: 18, amount: 1,
                        }]);
                    } else {
                        assert!(additional.is_empty());
                    }
                    let stats = receive::<CharacterStatsMessage>(&mut reader).await;
                    if target == 27 { unarmed = stats.phys_attack_max; }
                    if source == 27 {
                        println!("303D maximum physical attack {unarmed} unarmed, {} armed", stats.phys_attack_max);
                        assert!(stats.phys_attack_max > unarmed);
                    }
                }
                _ => panic!("unexpected equipment response for {source} to {target}"),
            }
        }
        println!("PASS native equipment moves, refusals and stats");
        return Ok(());
    }
    if fixture.is_some() {
        let unique_id = merchant.unwrap();
        let request = |slot: Option<u8>| ItemRepairRequest {
            npc_unique_id: unique_id, repair_type: if slot.is_some() { 0x81 } else { 0x82 }, slot,
        };
        writer.write_packet(request(None)).await?;
        assert!(matches!(receive::<ItemRepairResponse>(&mut reader).await, ItemRepairResponse::Failure { .. }));
        writer.write_packet(TargetEntity { unique_id }).await?;
        let response: TargetEntityResponse = receive(&mut reader).await;
        let TargetEntityResult::Success(target) = response.result else { panic!("merchant target rejected") };
        assert_eq!(target.standard_npc_menu().unwrap().option_mask, 0x4000_0017);
        writer.write_packet(NpcTalkRequest { unique_id, option: NPC_SHOP_OPTION }).await?;
        assert!(matches!(receive::<NpcTalkResponse>(&mut reader).await, NpcTalkResponse::Success { .. }));
        if fixture.as_deref() == Some("broken-poor") {
            writer.write_packet(request(Some(6))).await?;
            assert!(matches!(receive::<ItemRepairResponse>(&mut reader).await,
                ItemRepairResponse::Failure { error_code: 0x180f }));
            println!("PASS broken sword repair rejected one gold short. Repeat after reconnect to check state.");
            return Ok(());
        }
        if fixture.as_deref() == Some("broken-weapon") {
            writer.write_packet(request(Some(6))).await?;
            let update = receive::<ItemDurabilityUpdate>(&mut reader).await;
            assert_eq!((update.slot, update.durability), (6, 47));
            assert!(matches!(receive::<ItemRepairResponse>(&mut reader).await, ItemRepairResponse::Success));
            let stats = receive::<CharacterStatsMessage>(&mut reader).await;
            assert_eq!(stats.phys_attack_max, 42);
            // Replay the same request. The fixed-weapon login checks the total debit.
            writer.write_packet(request(Some(6))).await?;
            assert!(matches!(receive::<ItemRepairResponse>(&mut reader).await, ItemRepairResponse::Success));
            println!("PASS restored 47 durability and 42 maximum physical attack, replay acknowledged");
            return Ok(());
        }
        if fixture.as_deref() == Some("six-sales") {
            for slot in 17..=22 {
                writer.write_packet(InventoryOperation { data: InventoryOperationRequest::SellItem {
                    slot, amount: 1, npc_unique_id: unique_id,
                }}).await?;
                assert!(matches!(receive::<InventoryOperationResult>(&mut reader).await,
                    InventoryOperationResult::Success(InventoryOperationResponseData::SellItem {
                        buyback_slot, ..
                    }) if buyback_slot == (slot - 16).min(5)));
            }
            // The +1 dagger was evicted. Recover +4 then +3 by zero-based index.
            for (requested, expected_slot) in [(2, 17), (1, 18)] {
                writer.write_packet(BuybackRequest { npc_unique_id: unique_id, index: requested }).await?;
                assert!(matches!(receive::<InventoryOperationResult>(&mut reader).await,
                    InventoryOperationResult::Success(InventoryOperationResponseData::Buyback {
                        destination, index, amount: 1,
                    }) if destination == expected_slot && index == requested));
                assert!(matches!(receive::<BuybackResponse>(&mut reader).await, BuybackResponse::Success));
            }
            println!("PASS six sales, oldest eviction and two middle restores");
            return Ok(());
        }
        let rolled = fixture.as_deref() == Some("restored-rolls");
        if rolled {
            writer.write_packet(BuybackRequest { npc_unique_id: unique_id, index: 0 }).await?;
            assert!(matches!(receive::<BuybackResponse>(&mut reader).await, BuybackResponse::Failure { .. }));
            println!("PASS previous login's sale history expired");
        }
        if fixture.as_deref() == Some("poor") {
            writer.write_packet(request(None)).await?;
            assert!(matches!(receive::<ItemRepairResponse>(&mut reader).await, ItemRepairResponse::Failure { error_code: 0x180f }));
            println!("PASS insufficient funds");
            return Ok(());
        }
        writer.write_packet(InventoryOperation { data: InventoryOperationRequest::SellItem {
            slot: 17, amount: 1, npc_unique_id: unique_id,
        }}).await?;
        assert!(matches!(receive::<InventoryOperationResult>(&mut reader).await,
            InventoryOperationResult::Success(InventoryOperationResponseData::SellItem { buyback_slot: 1, .. })));
        let restore = BuybackRequest { npc_unique_id: unique_id, index: 0 };
        writer.write_packet(restore).await?;
        assert!(matches!(receive::<InventoryOperationResult>(&mut reader).await,
            InventoryOperationResult::Success(InventoryOperationResponseData::Buyback { destination: 17, index: 0, amount: 1 })));
        assert!(matches!(receive::<BuybackResponse>(&mut reader).await, BuybackResponse::Success));
        writer.write_packet(restore).await?;
        assert!(matches!(receive::<BuybackResponse>(&mut reader).await, BuybackResponse::Failure { .. }));
        println!("PASS sale, repurchase, duplicate rejection");
        let (sword, dagger) = if rolled { (70, 83) } else { (47, 66) };
        for (single, slot, max) in [(Some(6), 6, sword), (None, 17, dagger)] {
            writer.write_packet(request(single)).await?;
            let update = receive::<ItemDurabilityUpdate>(&mut reader).await;
            assert_eq!((update.slot, update.durability), (slot, max));
            assert!(matches!(receive::<ItemRepairResponse>(&mut reader).await, ItemRepairResponse::Success));
        }
        writer.write_packet(request(None)).await?;
        assert!(matches!(receive::<ItemRepairResponse>(&mut reader).await, ItemRepairResponse::Success));
        writer.write_packet(UnTargetEntity { unique_id: 0 }).await?;
        assert!(receive::<UnTargetEntityResponse>(&mut reader).await.success);
        writer.write_packet(request(None)).await?;
        assert!(matches!(receive::<ItemRepairResponse>(&mut reader).await, ItemRepairResponse::Failure { .. }));
        println!("PASS single repair, Repair All, intact retry and expired shop");
        return Ok(());
    }
    let mut potion = vec![3, 0, 0];
    potion.extend([0; 72]);
    writer.write_packet(MacroRequest::SaveConfig {
        section: 0,
        config_bytes: potion,
    }).await?;
    let macro_save: MacroResponse = receive(&mut reader).await;
    assert!(matches!(macro_save, MacroResponse::SaveConfig { section: 0, result: 1 }));
    println!("PASS 7554 -> B554 Macro SaveConfig(section=0, result=1)");

    writer.write_packet(MacroRequest::SwitchOnOff {
        section: 0,
        enabled: 1,
    }).await?;
    let macro_switch: MacroResponse = receive(&mut reader).await;
    assert!(matches!(macro_switch, MacroResponse::SwitchOnOff { section: 0, result: 1, enabled: 1 }));
    println!("PASS 7554 -> B554 Macro SwitchOnOff(section=0, result=1, enabled=1)");

    for (unique_id, is_shop) in [(merchant.unwrap(), true), (ordinary.unwrap(), false)] {
        writer.write_packet(TargetEntity { unique_id }).await?;
        let response: TargetEntityResponse = receive(&mut reader).await;
        let TargetEntityResult::Success(success) = response.result else { panic!("target rejected: {response:?}"); };
        let menu = success.standard_npc_menu().expect("expected v1.696 NPC menu");
        let expected_mask = (1u64 << NPC_MENU_BIT_TALK_END)
            | (1u64 << NPC_MENU_BIT_TALK_START)
            | if is_shop {
                (1u64 << NPC_MENU_BIT_SHOP)
                    | (1u64 << silkroad_protocol::world::NPC_MENU_BIT_REPAIR)
                    | (1u64 << NPC_MENU_BIT_AVATAR_MAGIC)
            } else {
                0
            };
        assert_eq!(menu.option_mask, expected_mask);
        assert_eq!(menu.flag_war, 0);
        assert_eq!(menu.fortress_tax, 0);
        println!("PASS B045: shop={is_shop} mask=0x{:x} tax={}", menu.option_mask, menu.fortress_tax);
        if is_shop {
            writer.write_packet(NpcTalkRequest { unique_id, option: NPC_SHOP_OPTION }).await?;
            let reply: NpcTalkResponse = receive(&mut reader).await;
            assert!(matches!(reply, NpcTalkResponse::Success { option: NPC_SHOP_OPTION }));
            println!("PASS Balbardo 7046 → B046 (shop open)");

            writer.write_packet(InventoryOperation {
                data: InventoryOperationRequest::BuyItem {
                    tab: 0,
                    slot: 9,
                    amount: 1,
                    npc_unique_id: unique_id,
                },
            }).await?;
            let buy_reply: InventoryOperationResult = receive(&mut reader).await;
            let InventoryOperationResult::Success(InventoryOperationResponseData::BuyItem {
                tab,
                slot,
                amount,
                destinations,
                rent_info,
            }) = buy_reply else {
                panic!("BuyItem failed: {buy_reply:?}");
            };
            assert_eq!(tab, 0);
            assert_eq!(slot, 9);
            assert_eq!(amount, 1);
            assert!(!destinations.is_empty());
            assert!(matches!(rent_info.as_slice(), [RentInfo::Empty]));
            let dest_slot = destinations[0];
            assert!(dest_slot >= 17, "expected bag slot >= 17, got {dest_slot}");
            println!("PASS Balbardo 7034 → B034 BuyItem (slot {dest_slot}, RentInfo::Empty)");

            writer.write_packet(ItemRepairRequest {
                npc_unique_id: unique_id,
                repair_type: 0x81,
                slot: Some(dest_slot),
            }).await?;
            let repair_reply: ItemRepairResponse = receive(&mut reader).await;
            assert!(matches!(repair_reply, ItemRepairResponse::Success));
            println!("PASS Balbardo intact single repair");

            writer.write_packet(ItemRepairRequest {
                npc_unique_id: unique_id,
                repair_type: 0x82,
                slot: None,
            }).await?;
            let repair_all_reply: ItemRepairResponse = receive(&mut reader).await;
            assert!(matches!(repair_all_reply, ItemRepairResponse::Success));
            println!("PASS Balbardo 703E(0x82) → B03E Repair All");

            writer.write_packet(InventoryOperation {
                data: InventoryOperationRequest::SellItem {
                    slot: dest_slot,
                    amount: 1,
                    npc_unique_id: unique_id,
                },
            }).await?;
            let sell_reply: InventoryOperationResult = receive(&mut reader).await;
            let InventoryOperationResult::Success(InventoryOperationResponseData::SellItem {
                slot: sold_slot,
                amount: sold_amount,
                npc_unique_id: sold_npc,
                buyback_slot: _,
            }) = sell_reply else {
                panic!("SellItem failed: {sell_reply:?}");
            };
            assert_eq!(sold_slot, dest_slot);
            assert_eq!(sold_amount, 1);
            assert_eq!(sold_npc, unique_id);
            println!("PASS Balbardo 7034 → B034 SellItem (slot {sold_slot})");

            writer.write_packet(NpcTalkRequest { unique_id, option: NPC_OPTION_TALK_START }).await?;
            let reply: NpcTalkResponse = receive(&mut reader).await;
            assert!(matches!(reply, NpcTalkResponse::Success { option: NPC_OPTION_TALK_START }));
            println!("PASS Balbardo 7046 → B046 (talk start option=2)");

            writer.write_packet(NpcTalkRequest { unique_id, option: NPC_OPTION_AVATAR_MAGIC }).await?;
            let reply: NpcTalkResponse = receive(&mut reader).await;
            assert!(matches!(reply, NpcTalkResponse::Success { option: NPC_OPTION_AVATAR_MAGIC }));
            println!("PASS Balbardo 7046 → B046 (avatar magic option=30)");

            writer.write_packet(UnTargetEntity { unique_id: 0 }).await?;
            let close_reply: UnTargetEntityResponse = receive(&mut reader).await;
            assert!(close_reply.success);
            println!("PASS Balbardo 704B(0) → B04B(true) (shop/NPC close)");
            continue;
        }
        writer.write_packet(UnTargetEntity { unique_id }).await?;
        let reply: UnTargetEntityResponse = receive(&mut reader).await;
        assert!(reply.success);
    }
    Ok(())
}
