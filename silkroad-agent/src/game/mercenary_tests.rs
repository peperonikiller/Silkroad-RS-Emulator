use super::*;
use crate::chat::fixture::{join, received};
use crate::comp::visibility::Visibility;
use crate::game::status::tests::dummy_skill;
use silkroad_data::common::{RefCommon, RefOrigin};
use silkroad_data::itemdata::{RefBiologicalType, RefItemData, RefItemRarity};
use silkroad_data::skilldata::SkillType;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_game_base::{Heading, ItemTypeData, LocalPosition};
use silkroad_protocol::local_guild::GuildState;
use skrillax_server::DetachedPeer;

const SLOT: u8 = 17;
/// Outside of every town.
const PLAIN: u16 = 17488;

pub(super) fn model(family: &str, level: u8) -> Option<Model> {
    let first = match family {
        "COS_GUILD_CH_SOLDIER1" => 9282,
        "COS_GUILD_CH_SOLDIER2" => 9422,
        "COS_GUILD_EU_SOLDIER1" => 10387,
        _ => return None,
    };
    Some(Model { ref_id: first + u32::from(level.clamp(1, LEVELS)) - 1, hp: 1_000, speeds: Agent::default() })
}

pub(super) fn arms(_: GameEntity) -> Option<&'static RefSkillData> {
    static SKILL: std::sync::OnceLock<RefSkillData> = std::sync::OnceLock::new();
    Some(SKILL.get_or_init(|| RefSkillData { range: 20, ..dummy_skill(SkillType::Action, vec![]) }))
}

pub(super) fn strike(
    _: &GameEntity, _: &RefSkillData, _: &GameEntity, _: &Monster, _: Option<&ActiveStatusEffects>,
) -> (Vec<DamageHitInstance>, u64) {
    let hit = DamageHitInstance { amount: 7, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false };
    (vec![hit], 100)
}

fn scrolls(name: &str) -> PlayerInventory {
    let reference = Box::leak(Box::new(RefItemData {
        common: RefCommon {
            service: true, ref_id: 9276, id: "ITEM_ETC_GUILD_CH_SOLDIER1_SCROLL".into(), type_id: SCROLL,
            country: RefOrigin::General, despawn_time: Duration::ZERO,
        },
        price: 0, npc_sell_price: None, repair_cost: 0, broken_repair_cost: 0, rarity: RefItemRarity::General,
        can_drop: true, public_drop: false, can_trade: true, can_store: true, storage_unit_price: 0,
        standard_exchange_flags: false, max_stack_size: 50, durability_range: [0; 2], range: None, required_level: None,
        equip_requirements: Default::default(), biological_type: RefBiologicalType::Both, params: [0; 4],
        linked_skill: Some(name.into()), extra_params: [0; 4], stone_option: None, socket_skills: None,
        processing: None, combat: Default::default(),
    }));
    let mut bag = PlayerInventory::for_test(49);
    let slot = bag.slot_from_raw(SLOT).unwrap();
    let type_data = ItemTypeData::Consumable { amount: 5 };
    bag.set_item(slot, Item { magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, variance: None, type_data }).unwrap();
    bag
}

fn at(x: f32) -> Position {
    Position::new(LocalPosition(PLAIN.into(), cgmath::Vector3::new(x, 0., 500.)).to_global(), Heading(0.))
}

fn game() -> App {
    let mut app = App::new();
    let config = GameConfig { max_follow_distance: 300., ..Default::default() };
    app.insert_resource(config)
        .init_resource::<Queue>()
        .init_resource::<EntityIdPool>()
        .init_resource::<ActionIdCounter>()
        .init_resource::<Time>();
    install(&mut app);
    app
}

fn login(app: &mut App, id: u32, name: &str, scroll: &str) -> (Entity, DetachedPeer) {
    let (player, peer) = join(app, id, name);
    app.world_mut().entity_mut(player).insert((
        scrolls(scroll), Health::new(100), at(500.), ActiveStatusEffects::default(), Leveled::new(30, 30),
        GameEntity { unique_id: 70 + id, ref_id: 1907 }, Visibility::with_radius(100.),
    ));
    app.world_mut().resource_mut::<Queue>().remember(player, GuildState { grade: 3, ..default() });
    (player, peer)
}

const FIRST: &str = "COS_GUILD_CH_SOLDIER1_001";

fn call(app: &mut App, player: Entity, peer: &DetachedPeer) -> Option<u16> {
    received::<ItemUseResponse>(peer);
    let request = ItemUseRequest { slot: SLOT, type_id: SCROLL.to_packed_le_bytes(), extra: vec![] };
    app.world_mut().write_message(PlayerInputEvent::new(player, request));
    app.update();
    // Keeps the other messages out of the way of the caller.
    match received::<ItemUseResponse>(peer)[..] {
        [ItemUseResponse::Success { .. }] => None,
        [ItemUseResponse::Failure { error_code }] => Some(error_code),
        ref other => panic!("{other:?}"),
    }
}

fn left(app: &App, player: Entity) -> u16 {
    let bag = app.world().get::<PlayerInventory>(player).unwrap();
    bag.get_item_at(bag.slot_from_raw(SLOT).unwrap()).map_or(0, |item| item.stack_size())
}

fn bodies(app: &mut App) -> Vec<(Entity, GameEntity, Mercenary)> {
    let mut query = app.world_mut().query::<(Entity, &GameEntity, &Mercenary)>();
    query.iter(app.world()).map(|(entity, body, mercenary)| (entity, *body, *mercenary)).collect()
}

fn pass(app: &mut App, seconds: u64) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(seconds));
    app.update();
    app.update();
}

#[test]
fn a_master_calls_two_of_one_kind_for_a_while() {
    let mut app = game();
    let (master, peer) = login(&mut app, 1, "Dawn", FIRST);
    assert_eq!((call(&mut app, master, &peer), left(&app, master)), (None, 4));
    let [(_, body, mercenary)] = bodies(&mut app)[..] else { panic!() };
    assert_eq!((body.ref_id, mercenary.owner.1.unique_id), (9282 + 29, 71), "the level of the master");
    assert_eq!(call(&mut app, master, &peer), None);
    assert_eq!((call(&mut app, master, &peer), left(&app, master)), (Some(TOO_MANY), 3));
    app.world_mut().entity_mut(master).insert(scrolls("COS_GUILD_CH_SOLDIER2_001"));
    assert_eq!((call(&mut app, master, &peer), left(&app, master)), (Some(OTHER_KIND), 5));
    pass(&mut app, 20 * 60);
    assert!(bodies(&mut app).is_empty() && app.world().resource::<Troops>().0.is_empty());
    let removed = received::<CompanionUpdate>(&peer);
    assert!(removed.len() == 2 && removed.iter().all(|one| matches!(one.change, CompanionChange::Removed)));
    assert_eq!(call(&mut app, master, &peer), None, "another kind after that");
    assert_eq!(bodies(&mut app)[0].1.ref_id, 9422 + 29);
}

#[test]
fn dismissal_is_limited_to_the_visible_troop_and_cannot_be_replayed() {
    let mut app = game();
    let (master, peer) = login(&mut app, 1, "Dawn", FIRST);
    let (other, visitor) = login(&mut app, 2, "Dusk", FIRST);
    for _ in 0..2 {
        assert_eq!(call(&mut app, master, &peer), None);
    }
    app.world_mut().write_message(PlayerInputEvent::new(other, DismissMercenaries));
    app.update();
    assert_eq!(received::<DismissMercenariesReply>(&visitor), [DismissMercenariesReply::Failure(0x4406)]);
    assert_eq!(bodies(&mut app).len(), 2);
    for _ in 0..2 {
        app.world_mut().write_message(PlayerInputEvent::new(master, DismissMercenaries));
    }
    app.update();
    let mut replies = Vec::new();
    let mut removed = 0;
    while let Some(packet) = peer.sent() {
        if let Some(reply) = packet.as_packet::<DismissMercenariesReply>() {
            replies.push(*reply);
        }
        if let Some(update) = packet.as_packet::<CompanionUpdate>() {
            assert!(matches!(update.change, CompanionChange::Removed));
            removed += 1;
        }
    }
    assert_eq!(replies, [DismissMercenariesReply::Success, DismissMercenariesReply::Failure(0x4406)]);
    assert_eq!(removed, 2);
    assert!(bodies(&mut app).is_empty());
    assert!(app.world().resource::<Troops>().0.is_empty());
    assert_eq!((left(&app, master), left(&app, other)), (3, 5));
}

#[test]
fn others_get_none_and_keep_the_scroll() {
    let mut app = game();
    let (member, m) = login(&mut app, 1, "Member", FIRST);
    app.world_mut().resource_mut::<Queue>().remember(member, GuildState { grade: 1, ..default() });
    let (foreign, f) = login(&mut app, 2, "Foreign", "COS_GUILD_EU_SOLDIER1_001");
    let (dead, d) = login(&mut app, 3, "Dead", FIRST);
    app.world_mut().get_mut::<Health>(dead).unwrap().current_health = 0;
    let (arena, a) = login(&mut app, 4, "Arena", FIRST);
    app.world_mut().entity_mut(arena).insert(FreePvp::in_team(1));
    for (player, peer, code) in
        [(member, &m, NO_RIGHT), (foreign, &f, OTHER_RACE), (dead, &d, BUSY), (arena, &a, WITH_CAPE)]
    {
        assert_eq!((call(&mut app, player, peer), left(&app, player)), (Some(code), 5));
    }
    assert!(bodies(&mut app).is_empty());
}

#[test]
fn the_window_comes_once_for_each_body() {
    let mut app = game();
    let (master, peer) = login(&mut app, 1, "Dawn", FIRST);
    let request = || ItemUseRequest { slot: SLOT, type_id: SCROLL.to_packed_le_bytes(), extra: vec![] };
    for _ in 0..3 {
        app.world_mut().write_message(PlayerInputEvent::new(master, request()));
    }
    app.update();
    pass(&mut app, 1);
    let mut shown: Vec<_> = received::<RidingInfo>(&peer).iter().map(|info| (info.vehicle, info.reference, info.hp)).collect();
    let mut known: Vec<_> = bodies(&mut app).iter().map(|(_, body, _)| (body.unique_id, body.ref_id, 1_000)).collect();
    shown.sort();
    known.sort();
    assert_eq!((shown.len(), left(&app, master)), (2, 3), "the third of three requests is refused");
    assert_eq!(shown, known);
}

#[test]
fn they_wait_for_a_master_who_is_away_but_the_time_runs() {
    let mut app = game();
    let (master, peer) = login(&mut app, 1, "Dawn", FIRST);
    assert_eq!(call(&mut app, master, &peer), None);
    app.world_mut().entity_mut(master).insert(FreePvp::in_team(1));
    app.update();
    assert!(bodies(&mut app).is_empty(), "not with a cape");
    app.world_mut().entity_mut(master).remove::<FreePvp>();
    app.update();
    let old = bodies(&mut app)[0].1.unique_id;
    app.world_mut().entity_mut(master).despawn();
    pass(&mut app, 60);
    assert!(bodies(&mut app).is_empty());
    let (again, _peer) = login(&mut app, 1, "Dawn", FIRST);
    pass(&mut app, 60);
    let [(_, body, mercenary)] = bodies(&mut app)[..] else { panic!() };
    assert!(mercenary.owner.0 == again && body.unique_id != old);
    app.world_mut().get_mut::<Position>(again).unwrap().move_to(at(900.).position());
    app.update();
    app.update();
    let [(moved, new, _)] = bodies(&mut app)[..] else { panic!() };
    assert_ne!(new.unique_id, body.unique_id, "too far behind");
    assert_eq!(app.world().get::<Position>(moved).unwrap().location().0, at(900.).location().0);
    app.world_mut().resource_mut::<Queue>().remember(again, GuildState { grade: 1, ..default() });
    pass(&mut app, 1);
    assert!(bodies(&mut app).is_empty() && app.world().resource::<Troops>().0.is_empty(), "no master any more");
}

#[test]
fn they_fight_what_the_master_fights_and_nobody_else() {
    let mut app = game();
    let (master, peer) = login(&mut app, 1, "Dawn", FIRST);
    let (other, _o) = login(&mut app, 2, "Dusk", FIRST);
    assert_eq!(call(&mut app, master, &peer), None);
    let rarity = EntityRarity::new(false, EntityRarityType::Normal);
    let mut spawn = |id, x| {
        let object = GameEntity { unique_id: id, ref_id: 1933 };
        (app.world_mut().spawn((object, at(x), Health::new(100), Monster { target: None, rarity })).id(), object)
    };
    let (near, far) = (spawn(200, 510.), spawn(201, 700.));
    let blow = |app: &mut App, source: (Entity, GameEntity), target: (Entity, GameEntity), origin| {
        let (source, target) = (EntityReference(source.0, source.1), EntityReference(target.0, target.1));
        let skill = arms(source.1).unwrap();
        app.world_mut().write_message(DamageReceiveEvent {
            primary: target, source, target, hits: vec![], threat_pct: 100,
            attack: SkillDefinition { origin, skill, instance: 1, prepared: false },
        });
        app.update();
    };
    let dealt = |app: &mut App| {
        app.update();
        let mut messages = app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>();
        messages.drain().filter(|hit| !hit.hits.is_empty()).map(|hit| (hit.source.0, hit.target.0, hit.hits[0].amount)).collect::<Vec<_>>()
    };
    let identity = |app: &App, player| (player, *app.world().get::<GameEntity>(player).unwrap());
    let (me, foe) = (identity(&app, master), identity(&app, other));
    app.update();
    assert!(dealt(&mut app).is_empty(), "nobody fights");
    blow(&mut app, me, foe, DamageOrigin::Direct);
    assert!(dealt(&mut app).is_empty(), "not against players");
    blow(&mut app, near, me, DamageOrigin::Direct);
    assert_eq!(dealt(&mut app), [(master, near.0, 7)], "defends its master");
    assert!(dealt(&mut app).is_empty(), "the pause between two blows");
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(60));
    assert_eq!(dealt(&mut app).len(), 1);
    // Another target is out of reach, so it walks there.
    blow(&mut app, me, far, DamageOrigin::Direct);
    pass(&mut app, 60);
    dealt(&mut app);
    let (soldier, ..) = bodies(&mut app)[0];
    assert!(app.world().get::<GoalTracker>(soldier).unwrap().follows(far.0));
    app.world_mut().get_mut::<Health>(far.0).unwrap().current_health = 0;
    app.update();
    app.update();
    assert!(app.world().get::<GoalTracker>(soldier).unwrap().follows(master));
}

#[test]
fn a_second_player_sees_whose_mercenary_it_is_and_that_it_goes() {
    use crate::game::player_activity::{update_player_activity, PlayerActivity};
    use crate::game::visibility::{clear_visibility, player_visibility_update, visibility_update};
    use silkroad_protocol::spawn::{EntityTypeSpawnData as Data, GroupEntitySpawnData, GroupSpawnDataContent as Content};
    let mut app = game();
    app.init_resource::<PlayerActivity>()
        .init_resource::<crate::chat::guild_extras::Plates>()
        .init_resource::<crate::chat::guild::Directory>()
        .init_resource::<crate::game::party::Parties>()
        .add_systems(Update, (update_player_activity, visibility_update).chain().after(lead))
        .add_systems(PostUpdate, player_visibility_update)
        .add_systems(Last, clear_visibility);
    let (master, peer) = login(&mut app, 1, "Dawn", FIRST);
    let (_, seen) = login(&mut app, 2, "Dusk", FIRST);
    assert_eq!(call(&mut app, master, &peer), None);
    let body = bodies(&mut app)[0].1;
    app.update();
    let groups = received::<GroupEntitySpawnData>(&seen);
    let is_ours = |entry: &&Content| {
        matches!(entry, Content::Spawn {
            data: Data::GuildSoldier { ref_id, unique_id, owner_name, body: 1907, owner: 71, spawn_event: None, .. },
        } if *ref_id == body.ref_id && *unique_id == body.unique_id && owner_name == "Dawn")
    };
    assert_eq!(groups.iter().flat_map(|group| &group.content).filter(is_ours).count(), 1);
    assert!(received::<RidingInfo>(&seen).is_empty(), "the window is for the master only");
    app.world_mut().entity_mut(master).despawn();
    app.update();
    app.update();
    let gone = received::<GroupEntitySpawnData>(&seen);
    assert!(gone.iter().flat_map(|group| &group.content).any(|entry| matches!(entry, Content::Despawn { id } if *id == body.unique_id)));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn the_shipped_scrolls_name_mercenaries_of_every_level() {
    use crate::world::WorldData;
    let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
    WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap()).unwrap();
    let items = crate::world::packed_test_items();
    for id in (9276..=9281).chain(10378..=10386) {
        let item = items.find_id(id).unwrap();
        assert!(item.common.type_id == SCROLL && item.params[0] == 20, "{id}");
        let family = item.linked_skill.as_deref().unwrap().strip_suffix("_001").unwrap();
        assert!(race_of(family) == Some(if id < 10000 { Race::Chinese } else { Race::European }), "{id}");
        for level in 1..=LEVELS {
            let model = shipped(family, level).unwrap();
            let shape = WorldData::characters().find_id(model.ref_id).unwrap();
            assert_eq!((shape.common.type_id.to_packed_u32(), shape.level), (TypeId(1, 2, 3, 5).to_packed_u32(), level));
            assert!(model.hp > 0 && weapon(GameEntity { unique_id: 1, ref_id: model.ref_id }).is_some(), "{family} {level}");
        }
    }
}

#[test]
fn the_client_hears_that_a_mercenary_walks() {
    let mut app = game();
    let (master, peer) = login(&mut app, 1, "Dawn", FIRST);
    assert_eq!(call(&mut app, master, &peer), None);
    let body = bodies(&mut app)[0].1;
    let shown = crate::sync::follower_steps(&mut app, master, &peer, body.unique_id);
    assert!((1..20).contains(&shown.messages), "{} messages in three seconds", shown.messages);
    assert!(shown.gap < 5., "{} units away from the shown way", shown.gap);
}
