use super::*;

/// Exercise the same NPC creation path as the agent, including pack service
/// flags, the actual shop groups, and each guard's independent travel source.
#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2 for iSRO 1.696"]
fn jangan_services_match_the_packed_town() {
    use crate::comp::{exp::Leveled, net::Client, npc::NPC};
    use crate::game::{chest::AccountChest, quest::QuestSession, target::*};
    use crate::input::PlayerInputEvent;
    use crate::world::EntityLookup;
    use silkroad_data::npc_pos::NpcPosition;
    use silkroad_game_base::GlobalPosition;
    use silkroad_protocol::magic_pop::{MagicPopOpenRequest, MagicPopOpenResponse};
    use silkroad_protocol::world::*;
    use skrillax_server::Connection;
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    )
    .unwrap();
    WorldData::load_data_from(&media).unwrap();
    caves::load(&media).unwrap();
    let positions: NpcPositionList = NpcPosition::from(&media).unwrap().into();
    let quests = StarterQuests::from_world(&positions, &silkroad_navmesh::GlobalNavmesh::default(), false);
    let mut config = GameConfig::default();
    config.systems.guild_extras = true;
    config.systems.avatar_options = true;
    config.systems.item_extras = true;
    config.systems.jobs = false;
    let mut app = App::new();
    app.init_resource::<EntityIdPool>()
        .insert_resource(config)
        .insert_resource(positions)
        .insert_resource(quests)
        .add_systems(Startup, spawn_npcs);
    app.update();
    let world = app.world_mut();
    let low = GlobalPosition::from_ingame_position(6160., 0., 900.).0;
    let high = GlobalPosition::from_ingame_position(6720., 0., 1380.).0;
    let mut counters = Vec::new();
    let mut seen = HashSet::new();
    let mut total = 0;
    for (entity, model, npc, place) in world.query::<(Entity, &GameEntity, &NPC, &Position)>().iter(world) {
        let pos = place.position().0;
        if !(low.x..=high.x).contains(&pos.x) || !(low.z..=high.z).contains(&pos.z) {
            continue;
        }
        let id = model.ref_id;
        let code = WorldData::character_code(id).unwrap();
        if id == 60002 {
            assert_eq!(code, "NPC_RUSTY_RAT");
            assert_eq!(npc.raw_heading, 32768); // Half turn from the railing toward the plaza.
            assert_eq!(npc.option_mask, 5);
            assert_eq!(pos, GlobalPosition::from_ingame_position(6425.5, -32.5, 1053.5).0);
        }
        seen.insert(id);
        total += 1;
        if matches!(id, 2010 | 2020 | 35148 | 35153) {
            continue;
        } // Job services are separate.
        counters.push((entity, model.unique_id, place.position(), code, npc.option_mask));
        let mask = npc.option_mask;
        assert_ne!(mask & (1 << NPC_MENU_BIT_TALK_END), 0, "{code}");
        let shop = matches!(id, 2003..=2005 | 2008 | 2009 | 2021 | 19520 | 38654 | 41224 | 44021);
        assert_eq!(mask & (1 << NPC_MENU_BIT_SHOP) != 0, shop, "{code}");
        assert_eq!(npc.menu == NpcMenu::Shop, shop, "{code}");
        assert_eq!(
            mask & (1 << NPC_MENU_BIT_STORAGE) != 0,
            matches!(id, 2013 | 2014),
            "{code}"
        );
        assert_eq!(
            mask & (1 << NPC_MENU_BIT_REPAIR) != 0,
            matches!(id, 2003 | 2004),
            "{code}"
        );
        assert_eq!(mask & (1 << NPC_MENU_BIT_WITHDRAW_SKILL) != 0, id == 2005, "{code}");
        assert_eq!(mask & (1 << NPC_MENU_BIT_AVATAR_MAGIC) != 0, id == 2003, "{code}");
        assert_eq!(
            mask & silkroad_protocol::local_guild::CREATE_MASK != 0,
            id == 2021,
            "{code}"
        );
        let gate = match id {
            // RustyRoad shares Kartino's Den route with Gisaeng Yumi.
            2046 => Some(34),
            2031 => Some(42),
            2034 => Some(43),
            2037 => Some(44),
            2035 => Some(45),
            _ => None,
        };
        assert_eq!(npc.travel, gate, "{code}");
        if mask & (1 << NPC_MENU_BIT_TALK_START) != 0 {
            assert!(
                include_str!("../../data/npc-dialogue-1696.tsv")
                    .lines()
                    .any(|row| row.split_once('\t').is_some_and(|(key, _)| key == code)),
                "{code}"
            );
        }
    }
    let fountain = usize::from(WorldData::characters().find_id(60002).is_some());
    assert_eq!((total, seen.len()), (58 + fountain, 57 + fountain)); // two circus bears
    assert_eq!(seen.contains(&60002), fountain == 1);
    let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
    let _guard = runtime.enter();
    let pool = sqlx::postgres::PgPoolOptions::new().connect_lazy("postgres://127.0.0.1:1/unused").unwrap();
    app.init_resource::<crate::game::inventory::checkout::Pending>()
        .init_resource::<crate::persistence::ProgressionWrites>()
        .init_resource::<crate::persistence::VitalWrites>()
        .insert_resource(crate::tasks::TaskCreator::from(runtime.clone()))
        .insert_resource(crate::ext::DbPool::from(pool))
        .init_resource::<Time<Real>>()
        .init_resource::<EntityLookup>()
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .add_message::<PlayerInputEvent<MagicPopOpenRequest>>()
        .add_message::<PlayerInputEvent<silkroad_protocol::magic_pop::MagicPopPlayRequest>>()
        .add_systems(Update, crate::game::magic_pop::handle_magic_pop_play)
        .add_message::<PlayerInputEvent<TargetEntity>>()
        .add_message::<PlayerInputEvent<UnTargetEntity>>()
        .add_message::<PlayerInputEvent<NpcTalkRequest>>()
        .add_systems(Update, (player_update_target, open_npc_shop).chain());
    let (connection, peer) = Connection::detached();
    let me = app
        .world_mut()
        .spawn((
            Client(connection),
            Player::for_test("visitor"),
            crate::comp::inventory::PlayerInventory::for_test(49),
            crate::comp::gold::GoldPouch::new(0),
            Health::new(100),
            Leveled::new(50, 50),
            QuestSession::default(),
            AccountChest::default(),
        ))
        .id();
    for (entity, unique_id, pos, code, base) in counters {
        app.world_mut()
            .resource_mut::<EntityLookup>()
            .add_entity(unique_id, entity);
        app.world_mut()
            .entity_mut(me)
            .insert(Position::new(pos, Heading::from(0u16)));
        app.world_mut()
            .write_message(PlayerInputEvent::new(me, TargetEntity { unique_id }));
        app.update();
        let packet = peer.sent().expect(code);
        let reply = packet.as_packet::<TargetEntityResponse>().unwrap();
        let TargetEntityResult::Success(data) = &reply.result else {
            panic!("selection rejected for {code}")
        };
        let menu = data.standard_npc_menu().expect(code);
        assert_eq!(app.world().get::<Target>(me).unwrap().entity(), entity, "{code}");
        // The test has no navigation mesh, so guard destinations are checked
        // above by source ID. Arena/rename services depend on the viewer.
        for option in [
            NPC_OPTION_TALK_START,
            NPC_OPTION_STORAGE,
            NPC_SHOP_OPTION,
            NPC_MENU_BIT_AVATAR_MAGIC,
        ] {
            let expected = base & (1 << option) != 0;
            assert_eq!(menu.option_mask & (1 << option) != 0, expected, "{code} {option}");
            if expected || option == NPC_SHOP_OPTION {
                app.world_mut()
                    .write_message(PlayerInputEvent::new(me, NpcTalkRequest { unique_id, option }));
                app.update();
                let packet = peer.sent().expect(code);
                let reply = packet.as_packet::<NpcTalkResponse>().unwrap();
                assert_eq!(
                    matches!(reply, NpcTalkResponse::Success { option: n } if *n == option),
                    expected,
                    "{code} {option}"
                );
                if option == NPC_SHOP_OPTION {
                    assert_eq!(
                        app.world().get::<OpenShop>(me).map(|s| s.0),
                        expected.then_some(entity),
                        "{code}"
                    );
                }
            }
        }
        if matches!(
            code,
            "NPC_CH_GACHA_MACHINE" | "NPC_CH_GACHA_OPERATOR" | "NPC_GACHA_LAMP_GENIE" | "NPC_CH_LOTTERY"
        ) {
            for far in [false, true] {
                if far {
                    app.world_mut()
                        .entity_mut(me)
                        .insert(Position::new(GlobalPosition(low), Heading::from(0u16)));
                }
                let request = MagicPopOpenRequest {
                    npc_unique_id: unique_id,
                };
                app.world_mut().write_message(PlayerInputEvent::new(me, request));
                app.update();
                let packet = peer.sent().expect(code);
                let answer = packet.as_packet::<MagicPopOpenResponse>().unwrap();
                assert_eq!(answer.result, 2, "{code} has no coupon to exchange");
            }
        }
        assert!(peer.sent().is_none(), "{code}");
    }
}
