//! Destructive only on the dedicated loopback alchemy fixture. See docs/alchemy.md.
use pk2_sync::sync::readonly::Pk2;
use silkroad_data::{characterdata::load_character_map, itemdata::load_item_map};
use silkroad_definitions::type_id::{ObjectItem, ObjectType};
use silkroad_protocol::alchemy::*;
use silkroad_protocol::auth::{AuthRequest, AuthResponse, AuthResult};
use silkroad_protocol::character::{
    CharacterJoinRequest, CharacterJoinResponse, CharacterJoinResult, CharacterStatsMessage, FinishLoading,
};
use silkroad_protocol::inventory::InventoryOperationResult;
use silkroad_protocol::spawn::register_ref_id;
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
        for _ in 0..16384 {
            match reader.next_packet().await {
                Ok(packet) if packet.opcode() == T::ID => return packet.into_packet::<T>().unwrap(),
                Ok(_) | Err(InStreamError::UnmatchedOpcode(_)) => continue,
                Err(err) => panic!("reading opcode {:04x}: {err:?}", T::ID),
            }
        }
        panic!("opcode {:04x} not received", T::ID);
    })
    .await
    .expect("response timed out")
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let addr = "127.0.0.1:25780";
    let token = std::env::var("SR_JOIN_PROBE_TOKEN")?.parse()?;
    let username = "alchtest".to_owned();
    let name = "AlchTest".to_owned();
    let pk2 = Pk2::open_readonly(std::env::var("SR_JOIN_MEDIA")?, "169841")?;
    let items = load_item_map(&pk2)?;
    silkroad_protocol::runtime::initialize_stone_ids(
        items.iter().map(|item| (item.common.ref_id, item.common.type_id)),
    );
    silkroad_protocol::runtime::initialize_equipment_ids(
        items
            .iter()
            .filter(|item| {
                matches!(
                    ObjectType::from_type_id(&item.common.type_id),
                    Some(ObjectType::Item(
                        ObjectItem::Equippable(_) | ObjectItem::Pet(_) | ObjectItem::Trade(_)
                    ))
                )
            })
            .map(|item| item.common.ref_id)
            .collect::<std::collections::HashSet<_>>(),
    );
    let chars = load_character_map(&pk2)?;
    register_ref_id(
        items
            .iter()
            .map(|entry| &entry.common)
            .chain(chars.iter().map(|entry| &entry.common))
            .filter_map(|entry| ObjectType::from_type_id(&entry.type_id).map(|kind| (entry.ref_id, kind)))
            .collect(),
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
        .register::<ReinforceRequest>()
        .register::<ReinforceResponse>()
        .register::<StoneRequest>()
        .register::<StoneResponse>()
        .register::<ProcessRequest>()
        .register::<ProcessResponse>()
        .register::<DismantleRequest>()
        .register::<SocketRequest>()
        .register::<UpgradeRequest>()
        .register::<DismantleResponse>()
        .register::<SocketResponse>()
        .register::<UpgradeResponse>()
        .register::<InventoryOperationResult>()
        .build()?;
    let (mut reader, mut writer) = TcpStream::connect(addr).await?.into_silkroad_stream(registry);
    silkroad_protocol::wire_entity::WireEntityCatalog::install(&reader.context());
    PassiveSecuritySetup::handle(&mut reader, &mut writer).await?;
    writer
        .write_packet(IdentityInformation::new("SR_Client".into(), 0))
        .await?;
    let _: IdentityInformation = receive(&mut reader).await;
    writer
        .write_packet(AuthRequest {
            token,
            username,
            password: String::new(),
            unknown: 0,
            mac_bytes: [0; 6],
        })
        .await?;
    let auth: AuthResponse = receive(&mut reader).await;
    assert!(matches!(auth.result, AuthResult::Success { .. }));
    writer
        .write_packet(CharacterJoinRequest {
            character_name: name.clone(),
        })
        .await?;
    let join: CharacterJoinResponse = receive(&mut reader).await;
    assert!(matches!(join.result, CharacterJoinResult::Success));
    let _: CharacterSpawnStart = receive(&mut reader).await;
    println!("PASS B001 and 34A5 for {name}");
    let spawn: CharacterSpawn = receive(&mut reader).await;
    assert_eq!(spawn.character_name, name);
    let gear = &spawn
        .inventory
        .items
        .as_ref()
        .unwrap()
        .inner
        .iter()
        .find(|i| i.slot == 17)
        .unwrap()
        .content_data;
    assert_eq!(gear.res_id, 71);
    let sword = gear.equipment_data.as_ref().unwrap();
    let _: CharacterSpawnEnd = receive(&mut reader).await;
    writer.write_packet(FinishLoading).await?;
    let _: CharacterFinished = receive(&mut reader).await;
    let mode = std::env::args().nth(1);
    let inventory = &spawn.inventory.items.as_ref().unwrap().inner;
    let at = |slot| {
        inventory
            .iter()
            .find(|item| item.slot == slot)
            .map(|item| &item.content_data)
    };
    let amount = |slot| at(slot).unwrap().expendable_data.as_ref().unwrap().stack_size;
    if mode.as_deref() == Some("job") {
        assert_eq!(at(42).unwrap().res_id, 34290);
        assert_eq!(at(43).unwrap().res_id, 35663);
        assert_eq!(amount(43), 1);
        for (method, slots) in [(18, vec![42, 43]), (5, vec![17, 44, 45]), (25, vec![17, 46])] {
            writer
                .write_packet(StoneRequest {
                    action: AlchemyAction::Combine { method, slots },
                })
                .await?;
            let result = receive::<StoneResponse>(&mut reader).await;
            let StoneResponse::Accepted(StoneResult::Finished { success: 1, item, .. }) = result else {
                panic!("method {method} failed: {result:?}");
            };
            assert!(!item.equipment.magic.is_empty());
            if method == 18 {
                assert_eq!(item.equipment.magic[0].packed, (1_u64 << 32) | 393);
            } else {
                assert_eq!(item.equipment.bindings_2.entries[0].packed, 2_u64 << 32);
            }
            tokio::time::sleep(Duration::from_millis(1050)).await;
        }
        println!("PASS job rune, attribute stone with catalyst and count-hold wheel");
        return Ok(());
    }
    if mode.as_deref() == Some("check-job") {
        let job = at(42).unwrap().equipment_data.as_ref().unwrap();
        assert_eq!(job.magic[0].packed, (1_u64 << 32) | 393);
        assert!((43..=46).all(|slot| at(slot).is_none()));
        assert_eq!(sword.magic.len(), 1);
        assert_eq!(sword.bindings_2.entries[0].packed, 2_u64 << 32);
        println!("PASS job and ordinary gear reconnect with exact costs");
        return Ok(());
    }
    if mode.as_deref() == Some("upgrade") {
        writer
            .write_packet(UpgradeRequest::Apply {
                method: 20,
                slots: vec![36, 38],
            })
            .await?;
        let denied = receive::<UpgradeResponse>(&mut reader).await;
        assert!(
            matches!(denied, UpgradeResponse::Rejected { method: 20, .. }),
            "{denied:?}"
        );
        writer
            .write_packet(UpgradeRequest::Apply {
                method: 20,
                slots: vec![36, 37],
            })
            .await?;
        let result = receive::<UpgradeResponse>(&mut reader).await;
        assert!(
            matches!(&result,UpgradeResponse::Accepted{method:20,result:UpgradeResult::Finished{target:36,material:37,result_id:4047,item:Some(item),costs}} if item.res_id==4047 && costs.len()==1 && costs[0].remaining==0),
            "{result:?}"
        );
        println!("PASS incompatible stone rejected, D11 to D12");
        tokio::time::sleep(Duration::from_millis(1050)).await;
        writer
            .write_packet(UpgradeRequest::Apply {
                method: 23,
                slots: vec![38, 39],
            })
            .await?;
        let result = receive::<UpgradeResponse>(&mut reader).await;
        assert!(
            matches!(
                &result,
                UpgradeResponse::Accepted {
                    method: 23,
                    result: UpgradeResult::Finished {
                        target: 39,
                        material: 38,
                        result_id: 0 | 4048 | 4049,
                        ..
                    }
                }
            ),
            "{result:?}"
        );
        println!("PASS rank attempt");
        tokio::time::sleep(Duration::from_millis(1050)).await;
        writer
            .write_packet(ReinforceRequest {
                action: AlchemyAction::Combine {
                    method: 32,
                    slots: vec![40, 41],
                },
            })
            .await?;
        let result = receive::<ReinforceResponse>(&mut reader).await;
        assert!(
            matches!(&result,ReinforceResponse::Accepted(ReinforceResult::Finished{success:1,item:Some(i),..}) if i.equipment.plus_level==1),
            "{result:?}"
        );
        println!("PASS relic reinforcement");
        return Ok(());
    }
    if mode.as_deref() == Some("upgraded") {
        let items = &spawn.inventory.items.as_ref().unwrap().inner;
        let get = |slot| items.iter().find(|i| i.slot == slot).map(|i| &i.content_data);
        assert_eq!(get(36).unwrap().res_id, 4047);
        assert!(get(37).is_none() && get(38).is_none() && get(41).is_none());
        assert!(matches!(get(39).unwrap().res_id, 4047..=4049));
        assert_eq!(get(40).unwrap().equipment_data.as_ref().unwrap().plus_level, 1);
        println!("PASS upgrade, rank and relic reconnect with exact costs");
        return Ok(());
    }
    if matches!(mode.as_deref(), Some("remove" | "empty")) {
        let entries = &spawn
            .inventory
            .items
            .as_ref()
            .unwrap()
            .inner
            .iter()
            .find(|i| i.slot == 32)
            .unwrap()
            .content_data
            .equipment_data
            .as_ref()
            .unwrap()
            .bindings_1
            .entries;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].slot, 1);
        if mode.as_deref() == Some("empty") {
            assert_eq!(entries[0].packed, 0);
            println!("PASS empty hole survives reconnect");
            return Ok(());
        }
        assert_eq!(entries[0].packed >> 32, 26599);
        assert_ne!(entries[0].packed as u16, 0);
        writer
            .write_packet(SocketRequest::Remove {
                method: 10,
                target: 32,
                index: 1,
            })
            .await?;
        let result = receive::<SocketResponse>(&mut reader).await;
        assert!(
            matches!(&result,SocketResponse::Accepted(SocketResult::Removed{item,..}) if item.equipment.bindings_1.entries[0].packed==0),
            "{result:?}"
        );
        println!("PASS socket rank survived reconnect, Destruction Rondo removed stone");
        return Ok(());
    }
    if mode.as_deref() == Some("rejoin") {
        assert_eq!(sword.plus_level, 1);
        assert_eq!(sword.magic.len(), 1);
        assert_eq!(sword.bindings_2.entries[0].packed, 2u64 << 32);
        assert_eq!((amount(18), amount(19)), (1, 1));
        assert!(inventory
            .iter()
            .filter(|it| it.slot < 32)
            .all(|it| !matches!(it.content_data.res_id, 40968 | 26496 | 6295 | 7465 | 7101 | 7492)));
        assert!(inventory.iter().any(|it| it.content_data.res_id == 6679
            && matches!(it.content_data.stone_assimilation, Some(5 | 10 | 20 | 30 | 35))));
        println!("PASS reconnect with +1, ADV +2, STR, exact costs and tablet assimilation");
        return Ok(());
    }
    if mode.as_deref() == Some("socket") {
        writer
            .write_packet(SocketRequest::Make {
                method: 8,
                target: 32,
                index: 3,
            })
            .await?;
        let result = receive::<SocketResponse>(&mut reader).await;
        assert!(
            matches!(result, SocketResponse::Rejected { action: 3, .. }),
            "{result:?}"
        );
        writer
            .write_packet(SocketRequest::Make {
                method: 8,
                target: 32,
                index: 1,
            })
            .await?;
        let result = receive::<SocketResponse>(&mut reader).await;
        assert!(
            matches!(&result,SocketResponse::Accepted(SocketResult::Made{item,..}) if item.equipment.bindings_1.entries[0].packed==0),
            "{result:?}"
        );
        println!("PASS invalid hole rejected and socket created");
        tokio::time::sleep(Duration::from_millis(1050)).await;
        writer
            .write_packet(SocketRequest::Insert {
                method: 9,
                target: 32,
                stone: 34,
                index: 1,
            })
            .await?;
        let result = receive::<SocketResponse>(&mut reader).await;
        assert!(
            matches!(&result,SocketResponse::Accepted(SocketResult::Inserted{item,..}) if item.equipment.bindings_1.entries[0].packed>>32==26599),
            "{result:?}"
        );
        println!("PASS socket stone inserted");
        return Ok(());
    }
    assert!(mode.as_deref().is_none_or(str::is_empty), "unknown probe mode");
    assert_eq!(sword.plus_level, 0);
    writer
        .write_packet(ReinforceRequest {
            action: AlchemyAction::Stop,
        })
        .await?;
    assert!(matches!(
        receive::<ReinforceResponse>(&mut reader).await,
        ReinforceResponse::Accepted(ReinforceResult::Stopped)
    ));
    writer.write_packet(UpgradeRequest::Cancel { method: 20 }).await?;
    assert!(matches!(
        receive::<UpgradeResponse>(&mut reader).await,
        UpgradeResponse::Accepted {
            method: 20,
            result: UpgradeResult::Cancelled
        }
    ));
    println!("PASS reinforcement stop and awaken cancellation");
    let action = |method, slots| AlchemyAction::Combine { method, slots };
    let pause = || tokio::time::sleep(Duration::from_millis(1050));
    writer
        .write_packet(ReinforceRequest {
            action: action(3, vec![17, 18, 18]),
        })
        .await?;
    let rejected = receive::<ReinforceResponse>(&mut reader).await;
    assert!(matches!(rejected, ReinforceResponse::Rejected { .. }), "{rejected:?}");
    println!("PASS duplicate slot rejected");
    pause().await;
    writer
        .write_packet(ReinforceRequest {
            action: action(3, vec![17, 18, 19]),
        })
        .await?;
    let result = receive::<ReinforceResponse>(&mut reader).await;
    assert!(
        matches!(&result,ReinforceResponse::Accepted(ReinforceResult::Finished{success:1,slot:17,item:Some(i),..}) if i.equipment.plus_level==1),
        "{result:?}"
    );
    writer
        .write_packet(ReinforceRequest {
            action: action(3, vec![17, 18, 19]),
        })
        .await?;
    assert!(matches!(
        receive::<ReinforceResponse>(&mut reader).await,
        ReinforceResponse::Rejected { .. }
    ));
    println!("PASS reinforcement and immediate replay rejection");
    pause().await;
    writer
        .write_packet(StoneRequest {
            action: action(4, vec![17, 20, 21]),
        })
        .await?;
    let result = receive::<StoneResponse>(&mut reader).await;
    assert!(
        matches!(&result,StoneResponse::Accepted(StoneResult::Finished{success:1,item,..}) if item.equipment.magic.len()==1),
        "{result:?}"
    );
    println!("PASS magic stone");
    pause().await;
    writer
        .write_packet(ReinforceRequest {
            action: action(8, vec![17, 22]),
        })
        .await?;
    let result = receive::<ReinforceResponse>(&mut reader).await;
    assert!(
        matches!(&result,ReinforceResponse::Accepted(ReinforceResult::Finished{success:1,item:Some(i),..}) if i.equipment.bindings_2.entries[0].packed==2u64<<32),
        "{result:?}"
    );
    println!("PASS advanced elixir");
    pause().await;
    writer
        .write_packet(ProcessRequest {
            action: action(2, vec![23, 24, 25, 26, 27]),
        })
        .await?;
    let result = receive::<ProcessResponse>(&mut reader).await;
    assert!(
        matches!(
            result,
            ProcessResponse::Accepted(ProcessResult::Finished {
                method: 2,
                result_id: 6679
            })
        ),
        "{result:?}"
    );
    println!("PASS STR tablet");
    pause().await;
    writer
        .write_packet(ProcessRequest {
            action: action(1, vec![28, 29]),
        })
        .await?;
    let result = receive::<ProcessResponse>(&mut reader).await;
    assert!(
        matches!(
            result,
            ProcessResponse::Accepted(ProcessResult::Finished { method: 1, .. })
        ),
        "{result:?}"
    );
    println!("PASS Void Rondo");
    pause().await;
    writer.write_packet(DismantleRequest { slots: vec![30, 31] }).await?;
    let result = receive::<DismantleResponse>(&mut reader).await;
    assert!(matches!(result, DismantleResponse::Success), "{result:?}");
    println!("PASS Destroyer Rondo");
    Ok(())
}
