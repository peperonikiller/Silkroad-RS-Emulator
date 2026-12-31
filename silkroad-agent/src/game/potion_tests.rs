use super::*;
use crate::agent::{component::Agent, goal::GoalTracker};
use crate::comp::{
    exp::{Leveled, SP},
    inventory::PlayerInventory,
    player::{Buffed, StatPoints},
    visibility::Visibility,
};
use crate::ext::{ActionIdCounter, Navmesh};
use crate::game::{
    companions::tests::{item, Game},
    inventory::{checkout, handle_item_use_input},
};
use crate::sync::SynchronizationCollector;
use silkroad_definitions::TypeId;
use silkroad_game_base::{Item, Stats};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use silkroad_protocol::world::{EntityBarUpdateSource, EntityBarUpdates, EntityBarsUpdate};
use skrillax_server::DetachedPeer;

fn vigor() -> Item {
    let mut potion = item(18, TypeId(3, 3, 1, 3), 5);
    let mut reference = potion.reference.clone();
    reference.params = [120, 0, 120, 0];
    potion.reference = Box::leak(Box::new(reference));
    potion
}

fn setup() -> (Game, Entity, DetachedPeer) {
    let mut game = Game::bare();
    game.app
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .init_resource::<ActionIdCounter>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<checkout::Pending>()
        .init_resource::<Time<Real>>()
        .add_message::<crate::game::titles::Achieved>()
        .add_message::<EntityDeath>()
        .add_systems(Update, (tick, handle_item_use_input).chain());
    crate::sync::install_bar_sync(&mut game.app);
    let (who, peer) = game.join(1, &[(17, vigor())]);
    game.app.world_mut().entity_mut(who).insert((
        Mana {
            current_mana: 50,
            max_mana: 1500,
            change: None,
        },
        Health {
            current_health: 100,
            max_health: 2500,
            change: None,
        },
        ActiveStatusEffects::default(),
        Agent::default(),
        SP::new(0),
        Buffed::default(),
        GoalTracker::default(),
        AgentStateQueue::default(),
        StatPoints::new(Stats::new(85, 30), 0),
    ));
    (game, who, peer)
}

fn drink(game: &mut Game, who: Entity, slot: u8) {
    game.send(
        who,
        ItemUseRequest {
            slot,
            type_id: TypeId(3, 3, 1, 3).to_packed_le_bytes(),
            extra: vec![],
        },
    );
}

fn advance(game: &mut Game, who: Entity, ms: u64) -> (u32, u32) {
    game.app
        .world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_millis(ms));
    game.app.update();
    let actor = game.app.world().entity(who);
    (
        actor.get::<Health>().unwrap().current_health,
        actor.get::<Mana>().unwrap().current_mana,
    )
}

#[test]
fn auto_mp_refill_follows_last_receipt_and_keeps_the_cooldown() {
    use crate::game::macro_settings::MacroSession;
    use silkroad_protocol::inventory::{InventoryOperationResponseData::UpdateSlots, InventoryOperationResult};
    use silkroad_protocol::macro_settings::{PotionConfig, PotionRule};

    for (enabled, checked, id, refill) in [(true, true, 12, true), (false, true, 12, false),
        (true, false, 12, false), (true, true, 15, false)] {
        let (mut game, who, own) = setup();
        let config = PotionConfig::default().update([
            PotionRule::default(), PotionRule { item: id, checked, percent: 49 },
        ]).snapshot(enabled);
        game.app.world_mut().entity_mut(who).insert(MacroSession::restore(vec![(0, config.body().to_vec(), enabled)]));
        let kind = TypeId(3, 3, 1, 2);
        let mut bag = game.app.world_mut().get_mut::<PlayerInventory>(who).unwrap();
        let first = bag.slot_from_raw(25).unwrap();
        let reserve = bag.slot_from_raw(26).unwrap();
        bag.set_item(first, item(12, kind, 1)).unwrap();
        bag.set_item(reserve, item(12, kind, 5)).unwrap();
        let request = || ItemUseRequest { slot: 25, type_id: kind.to_packed_le_bytes(), extra: vec![] };
        game.send(who, request());
        game.send(who, request());
        let deeds = game.app.world_mut().resource_mut::<Messages<crate::game::titles::Achieved>>()
            .drain().map(|event| (event.player, event.deed)).collect::<Vec<_>>();
        assert_eq!(deeds, [(who, crate::game::titles::catalog::Deed::UseItem(kind.to_packed_le_bytes()))]);
        let mut replies = Vec::new();
        while let Some(packet) = own.sent() {
            if let Some(reply) = packet.as_packet::<ItemUseResponse>() {
                replies.push(match reply {
                    ItemUseResponse::Success { slot: 25, remaining_amount: 0, .. } => "empty",
                    ItemUseResponse::Failure { .. } => "reject",
                    _ => panic!("unexpected receipt"),
                });
            }
            if let Some(reply) = packet.as_packet::<InventoryOperationResult>() {
                assert!(matches!(reply, InventoryOperationResult::Success(UpdateSlots {
                    source_slot: 26, target_slot: 25, amount: 5, ..
                })));
                replies.push("move");
            }
        }
        let mut bag = game.app.world_mut().get_mut::<PlayerInventory>(who).unwrap();
        if refill {
            assert_eq!(replies, ["empty", "move", "reject"]);
            assert_eq!(bag.get_item_at(first).unwrap().stack_size(), 5);
            assert!(bag.get_item_at(reserve).is_none());
            assert_eq!(bag.take_final_slots().len(), 2);
        } else {
            assert_eq!(replies, ["empty", "reject"]);
            assert!(bag.get_item_at(first).is_none());
            assert_eq!(bag.get_item_at(reserve).unwrap().stack_size(), 5);
        }
    }
}

#[test]
fn scaling_and_rounding_use_each_attribute_once() {
    assert_eq!(scaled(120, 1, 20), 125);
    assert_eq!(scaled(220, 40, 100), 590);
    assert_eq!(scaled(820, 110, 400), 13926);
    assert_eq!(scaled(820, 110, 130), 9318);
    assert_eq!(scaled(-1, 110, 400), 0);
    assert_eq!(scaled(isize::MAX, 255, u16::MAX), u32::MAX);
}

#[test]
fn auto_vigor_uses_blessed_stats_once_and_shows_one_effect() {
    use crate::game::status::{build_skill_buff, tests::dummy_skill};
    use silkroad_data::skilldata::{SkillParam, SkillType};
    let (mut game, who, own) = setup();
    let (other, nearby) = game.join(2, &[]);
    for (from, to) in [(who, other), (other, who)] {
        let object = *game.app.world().get::<GameEntity>(to).unwrap();
        game.app
            .world_mut()
            .get_mut::<Visibility>(from)
            .unwrap()
            .entities_in_radius
            .insert(EntityReference(to, object));
    }
    let skill = dummy_skill(
        SkillType::Action,
        vec![SkillParam::IncreaseStr {
            amount: 25,
            unknown: 50,
        }],
    );
    let mut status = ActiveStatusEffects::default();
    status.add_or_replace_buff(build_skill_buff(&skill, 1, 100, 100));
    game.app
        .world_mut()
        .entity_mut(who)
        .insert((StatPoints::new(Stats::new(60, 30), 0), status));
    drink(&mut game, who, 17 | 0x80);
    game.app
        .world_mut()
        .entity_mut(who)
        .insert((Leveled::new(110, 110), ActiveStatusEffects::default()));
    assert_eq!(advance(&mut game, who, 999), (142, 87));
    assert_eq!(advance(&mut game, who, 1), (184, 124));
    assert_eq!(advance(&mut game, who, 1000), (226, 162));
    assert_eq!(advance(&mut game, who, 1000), (268, 199));
    assert_eq!(advance(&mut game, who, 1000), (310, 237));
    assert_eq!(advance(&mut game, who, 9000), (310, 237));
    for (index, peer) in [own, nearby].iter().enumerate() {
        let mut receipts = 0;
        let mut bars = Vec::new();
        while let Some(packet) = peer.sent() {
            if let Some(reply) = packet.as_packet::<ItemUseResponse>() {
                assert!(matches!(
                    reply,
                    ItemUseResponse::Success {
                        remaining_amount: 4,
                        ..
                    }
                ));
                receipts += 1;
            }
            if let Some(b) = packet.as_packet::<EntityBarsUpdate>() {
                assert!(matches!(b.updates, EntityBarUpdates::Both { .. }));
                bars.push(matches!(b.source, EntityBarUpdateSource::Potion));
            }
        }
        assert_eq!(receipts, 1 - index);
        assert_eq!(bars, [true, false, false, false, false]);
    }
}

#[test]
fn cooldown_rejection_and_overlapping_doses_do_not_duplicate_or_replace_ticks() {
    let (mut game, who, _peer) = setup();
    drink(&mut game, who, 17);
    drink(&mut game, who, 17);
    assert_eq!(advance(&mut game, who, 1000), (184, 124));
    drink(&mut game, who, 17);
    assert_eq!(advance(&mut game, who, 0), (226, 161));
    assert_eq!(advance(&mut game, who, 3000), (478, 386));
    assert_eq!(advance(&mut game, who, 1000), (520, 424));
    let inv = game.app.world().get::<PlayerInventory>(who).unwrap();
    assert_eq!(inv.get_item_at(inv.slot_from_raw(17).unwrap()).unwrap().stack_size(), 3);
}

#[test]
fn projected_full_bars_discard_redundant_healing_independently() {
    let (mut game, who, _peer) = setup();
    game.app.world_mut().get_mut::<Health>(who).unwrap().max_health = 300;
    drink(&mut game, who, 17);
    advance(&mut game, who, 1000);
    drink(&mut game, who, 17);
    assert_eq!(advance(&mut game, who, 0), (184, 161));
    game.app.world_mut().get_mut::<Health>(who).unwrap().reduce(60);
    assert_eq!(advance(&mut game, who, 5000), (250, 424));
}

#[test]
fn a_full_bar_between_installments_stops_only_its_own_recovery() {
    for hp_full in [true, false] {
        let (mut game, who, _peer) = setup();
        drink(&mut game, who, 17);
        assert_eq!(advance(&mut game, who, 0), (142, 87));

        // Taking off a bonus item can fill a bar before the next installment.
        let world = game.app.world_mut();
        if hp_full {
            world.get_mut::<Health>(who).unwrap().increase_max(142);
        } else {
            world.get_mut::<Mana>(who).unwrap().increase_max(87);
        }
        assert_eq!(advance(&mut game, who, 500), (142, 87));
        let world = game.app.world_mut();
        world.get_mut::<Health>(who).unwrap().increase_max(2500);
        world.get_mut::<Mana>(who).unwrap().increase_max(1500);

        let expected = if hp_full { (142, 237) } else { (310, 87) };
        assert_eq!(advance(&mut game, who, 3500), expected);
    }
}

#[test]
fn full_health_does_not_cancel_pending_zombie_damage() {
    let (mut game, who, _peer) = setup();
    drink(&mut game, who, 17);
    let world = game.app.world_mut();
    world.get_mut::<ActiveStatusEffects>(who).unwrap().bad_status.apply(BadStatusType::Zombie, 60000, 0, 1, 2);
    world.get_mut::<Health>(who).unwrap().upgrade(2500);
    assert_eq!(advance(&mut game, who, 500), (2500, 87));
    assert_eq!(advance(&mut game, who, 500), (2458, 124));
}

#[test]
fn zombie_changes_mid_dose_and_lethal_damage_cancels_the_tail() {
    let (mut game, who, _peer) = setup();
    drink(&mut game, who, 17);
    game.app
        .world_mut()
        .get_mut::<ActiveStatusEffects>(who)
        .unwrap()
        .bad_status
        .apply(BadStatusType::Zombie, 60000, 0, 1, 2);
    assert_eq!(advance(&mut game, who, 1000), (100, 124));
    assert_eq!(advance(&mut game, who, 3000).0, 0);
    assert_eq!(
        game.app
            .world_mut()
            .resource_mut::<Messages<EntityDeath>>()
            .drain()
            .count(),
        1
    );
    game.app
        .world_mut()
        .entity_mut(who)
        .insert((Health::new(500), ActiveStatusEffects::default()));
    assert_eq!(advance(&mut game, who, 1000).0, 500);
}

#[test]
fn loading_or_death_cancels_future_ticks() {
    for loading in [false, true] {
        let (mut game, who, _peer) = setup();
        drink(&mut game, who, 17);
        if loading {
            game.app.world_mut().get_mut::<Player>(who).unwrap().character.state = SpawningState::Loading;
        } else {
            game.app.world_mut().get_mut::<Health>(who).unwrap().current_health = 0;
        }
        advance(&mut game, who, 1);
        game.app.world_mut().get_mut::<Player>(who).unwrap().character.state = SpawningState::Finished;
        game.app.world_mut().get_mut::<Health>(who).unwrap().current_health = 10;
        assert_eq!(advance(&mut game, who, 5000), (10, 87));
    }
}

#[test]
#[ignore = "requires the local 1.696 SILKROAD_MEDIA_PK2"]
fn packed_potions_and_grains_use_their_actual_channels() {
    let items = crate::world::packed_test_items();
    for (first, has_hp, has_mp) in [(4, true, false), (11, false, true), (18, true, true)] {
        for (i, base) in [120, 220, 370, 570, 820, 0].into_iter().enumerate() {
            let row = items.find_id(first + i as u32).unwrap();
            let mut hp = Health::new(40003);
            let mut mp = Mana::with_max(30007);
            hp.current_health = 1;
            mp.current_mana = 0;
            let mut potions = PotionRecovery::default();
            let status = ActiveStatusEffects::default();
            potions.drink(
                Duration::ZERO,
                row.params,
                110,
                Stats::new(400, 130),
                &status,
                &mut hp,
                &mut mp,
            );
            let expected = |enabled: bool, stat, max: u32| {
                if !enabled {
                    0
                } else if base == 0 {
                    max / 4
                } else {
                    scaled(base, 110, stat)
                }
            };
            let (h, m) = (expected(has_hp, 400, 40003), expected(has_mp, 130, 30007));
            let divisor = if base == 0 { 1 } else { 5 };
            assert_eq!(
                (hp.current_health, mp.current_mana),
                (1 + h / divisor, m / divisor),
                "item {}",
                row.common.ref_id
            );
            let later = Duration::from_secs(4);
            assert_eq!(
                (potions.hp.advance(later), potions.mp.advance(later)),
                (h - h / divisor, m - m / divisor)
            );
        }
    }
}

#[test]
#[ignore = "requires a migrated disposable DATABASE_URL"]
fn potion_database_saves_paid_vitals_and_consumes_one_item() -> Result<(), sqlx::Error> {
    use crate::comp::{gold::GoldPouch, inventory::save_inventory, pos::Position};
    use crate::persistence::{ApplyToDatabase, VitalSnapshot};
    let (mut game, who, _peer) = setup();
    let snapshot = |game: &Game| {
        let e = game.app.world().entity(who);
        VitalSnapshot::new(
            e.get::<Position>().unwrap(),
            e.get::<Health>().unwrap(),
            e.get::<Mana>().unwrap(),
            e.get::<GoldPouch>().unwrap(),
        )
    };
    drink(&mut game, who, 17);
    let first = snapshot(&game);
    let changes = game
        .app
        .world_mut()
        .get_mut::<PlayerInventory>(who)
        .unwrap()
        .take_final_slots();
    assert_eq!(changes.len(), 1);
    advance(&mut game, who, 4000);
    assert!(game
        .app
        .world_mut()
        .get_mut::<PlayerInventory>(who)
        .unwrap()
        .take_final_slots()
        .is_empty());
    let last = snapshot(&game);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("DATABASE_URL").unwrap())
            .await?;
        sqlx::raw_sql(
            "CREATE TEMP TABLE characters AS SELECT * FROM public.characters WITH NO DATA;
            INSERT INTO characters (id) VALUES (1);
            CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING ALL);",
        )
        .execute(&pool)
        .await?;
        save_inventory(&pool, 1, &changes, None).await?;
        for (state, expected) in [(first, (142, 87, 4)), (last, (310, 237, 4))] {
            state.apply(1, &pool).await?;
            let row: (i32, i32, i16) = sqlx::query_as(
                "SELECT current_hp, current_mp, amount FROM characters
                JOIN character_items ON characters.id = character_id WHERE character_id = 1 AND item_obj_id = 18",
            )
            .fetch_one(&pool)
            .await?;
            assert_eq!(row, expected);
        }
        Ok(())
    })
}
