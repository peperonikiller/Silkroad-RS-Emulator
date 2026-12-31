use super::*;
use crate::comp::exp::{Experienced, SP};
use crate::comp::{EntityReference, GameEntity};
use crate::config::GameConfig;
use crate::game::exp::{receive_experience, LevelUpEvent, ReceiveExperienceEvent};
use std::num::NonZeroU8;

const NOW: i64 = 1_000_000;

fn made(ref_id: u32, kind: TypeId, params: [isize; 4], lowest: u8, highest: u8) -> Item {
    let mut item = crate::game::companions::tests::item(ref_id, kind, 2);
    let mut reference = item.reference.clone();
    reference.params = params;
    reference.required_level = NonZeroU8::new(lowest);
    reference.equip_requirements.up_to = NonZeroU8::new(highest);
    item.reference = Box::leak(Box::new(reference));
    item
}

fn letters(word: &[u8; 4]) -> isize {
    u32::from_be_bytes(*word) as isize
}

fn draft(item: Item) -> Draft {
    let mut bag = PlayerInventory::for_test(20);
    let slot = bag.slot_from_raw(17).unwrap();
    bag.set_item(slot, item).unwrap();
    Draft::new(&bag, GoldPouch::new(0))
}

fn using(item: &Item, slot: u8) -> ItemUseRequest {
    ItemUseRequest { slot, type_id: item.reference.common.type_id.to_packed_le_bytes(), extra: vec![] }
}

fn left(draft: &Draft) -> u16 {
    draft.inventory.get_item_at(draft.inventory.slot_from_raw(17).unwrap()).map_or(0, Item::stack_size)
}

#[test]
fn berserk_look_scroll_spends_one_and_never_grants_a_combat_bonus() {
    for (id, seconds) in [(41201, 3600), (41324, 3600), (41421, 7200), (41431, 10800)] {
        let item = made(id, TypeId(3, 3, 13, 13), [6, seconds, -1, -1], 0, 0);
        let request = using(&item, 17);
        let mut bag = draft(item);
        let mut running = Boosters::default();
        let Reply::Boost { boosts, .. } = plan(&mut bag, &request, 20, BerserkLevel(0), false, &running, NOW).unwrap()
        else { panic!("expected a timed appearance") };
        assert_eq!(left(&bag), 1);
        assert_eq!(boosts[0].until, NOW + seconds as i64 * 1000);
        running.start(boosts);
        assert_eq!(running.longer_berserk(NOW).as_secs(), 0);
        assert_eq!(running.raise(Kind::Experience, 100, NOW), 100);
        let later = NOW + 120_000;
        let Reply::Boost { boosts, .. } = plan(&mut bag, &request, 20, BerserkLevel(0), false, &running, later).unwrap()
        else { panic!("expected a replacement") };
        assert_eq!(left(&bag), 0);
        assert_eq!(running.running[0].until, NOW + seconds as i64 * 1000, "unchanged before commit");
        assert!(bag.progress == Some(Progress::Boost(boosts.clone())));
        running.start(boosts);
        assert_eq!(running.running.len(), 1);
        assert_eq!(running.running[0].until, later + seconds as i64 * 1000);
    }
    for (id, params) in [(9259, [1, 60, 300, -1]), (41201, [6, 0, -1, -1]), (41201, [5, 3600, -1, -1])] {
        assert!(look::effect(made(id, TypeId(3, 3, 13, 13), params, 0, 0).reference, NOW).is_none());
    }
}

#[test]
fn a_scroll_raises_its_own_kind_until_it_ends() {
    let item = made(1, BOOSTER, [3600, 2, 100, 0], 0, 0);
    let boosts = effects(item.reference, |_| None, NOW);
    assert_eq!(boosts, [Boost { budget:Default::default(),kind: Kind::SkillExperience, item: 1, percent: 100, refills: 0, until: NOW + 3_600_000 }]);
    let mut boosters = Boosters::default();
    boosters.start(boosts);
    assert_eq!(boosters.raise(Kind::SkillExperience, 150, NOW), 300);
    assert_eq!(boosters.raise(Kind::Experience, 150, NOW), 150);
    assert_eq!(boosters.raise(Kind::SkillExperience, 150, NOW + 3_599_999), 300);
    assert_eq!(boosters.raise(Kind::SkillExperience, 150, NOW + 3_600_000), 150);
    assert_eq!(boosters.raise(Kind::SkillExperience, u64::MAX, NOW), u64::MAX);
}

#[test]
fn the_item_data_names_the_effect() {
    let kinds = |id, kind, params, find: fn(u32) -> Option<&'static RefItemData>| {
        effects(made(id, kind, params, 0, 0).reference, find, NOW).iter().map(|b| (b.kind, b.item, b.percent)).collect::<Vec<_>>()
    };
    let none = |_| None;
    let (exp, skill) = (Kind::Experience, Kind::SkillExperience);
    assert_eq!(kinds(1, BOOSTER, [60, 3, 50, 0], none), [(exp, 1, 50), (skill, 1, 50)]);
    assert_eq!(kinds(2, EFFECT, [60, letters(b"peru"), 30, 1], none), [(exp, 2, 30)]);
    assert_eq!(kinds(3, EFFECT, [60, letters(b"psru"), 30, 1], none), [(skill, 3, 30)]);
    assert_eq!(kinds(4, EFFECT, [60, letters(b"seru"), 30, 1], none), [(skill, 4, 30)]);
    // The berserk scrolls hold seconds.
    assert_eq!(kinds(5, EFFECT, [60, letters(b"\0pht"), 5, 0], none), [(Kind::Berserk, 5, 5)]);
    // An unknown kind, and values that say nothing.
    assert!(kinds(6, BOOSTER, [60, 4, 50, 0], none).is_empty());
    assert!(kinds(7, BOOSTER, [0, 1, 50, 0], none).is_empty());
    assert!(kinds(8, BOOSTER, [60, 1, -1, 0], none).is_empty());
    fn part(id: u32) -> Option<&'static RefItemData> {
        let effect = if id == 24288 { b"peru" } else { b"psru" };
        Some(made(id, EFFECT, [3600, letters(effect), 100, 1], 0, 0).reference)
    }
    assert_eq!(kinds(24196, PACKAGE, [3600, 1, -1, -1], part), [(exp, 24288, 100), (skill, 24290, 100)]);
    assert!(kinds(24196, PACKAGE, [3600, 1, -1, -1], none).is_empty(), "no half package");
    // Real premium IDs can resolve as tickets once another test loads Media.
    assert!(kinds(u32::MAX, PACKAGE, [3600, 1, -1, -1], part).is_empty(), "unknown package");
}

#[test]
fn a_booster_is_taken_once_and_only_when_it_may_run() {
    let item = made(1, BOOSTER, [3600, 1, 100, 0], 50, 100);
    let idle = Boosters::default();
    let ask = |draft: &mut Draft, request: &ItemUseRequest, level, boosters: &Boosters| {
        plan(draft, request, level, BerserkLevel(0), false, boosters, NOW)
    };
    let request = using(&item, 17);
    let mut paid = draft(item);
    let reply = ask(&mut paid, &request, 50, &idle).unwrap();
    let Reply::Boost { used, boosts } = reply else { panic!("a booster") };
    assert_eq!(used, ItemUseResponse::Success { slot: 17, remaining_amount: 1, type_id: request.type_id });
    assert_eq!(left(&paid), 1);
    assert!(paid.progress == Some(Progress::Boost(boosts.clone())));

    let mut running = Boosters::default();
    running.start(boosts);
    let wrong = ItemUseRequest { type_id: [0; 4], ..request.clone() };
    let long = ItemUseRequest { extra: vec![1], ..request.clone() };
    for (request, level, boosters, code) in [
        (&request, 49, &idle, codes::LEVEL_TOO_LOW),
        (&request, 101, &idle, codes::CANNOT_BE_USED),
        (&request, 50, &running, codes::ALREADY_IN_USE),
        (&wrong, 50, &idle, codes::INVALID_ITEM),
        (&long, 50, &idle, codes::INVALID_ITEM),
    ] {
        let mut draft = draft(item);
        assert_eq!(ask(&mut draft, request, level, boosters), Err(code));
        assert!(left(&draft) == 2 && draft.progress.is_none(), "nothing is taken");
    }
    // The other kind may run at the same time, and the same one again when it is over.
    let skill = made(2, BOOSTER, [3600, 2, 100, 0], 0, 0);
    assert!(ask(&mut draft(skill), &using(&skill, 17), 50, &running).is_ok());
    let both = made(3, BOOSTER, [3600, 3, 100, 0], 0, 0);
    assert_eq!(ask(&mut draft(both), &using(&both, 17), 50, &running), Err(codes::ALREADY_IN_USE));
    assert!(plan(&mut draft(item), &request, 50, BerserkLevel(0), false, &running, NOW + 3_600_000).is_ok());
}

#[test]
fn an_energy_of_life_asks_for_its_berserk_level() {
    for lowest in 1..=4 {
        let mut item = made(1, BOOSTER, [3600, 1, 5, 0], 95, 0);
        let mut reference = item.reference.clone();
        reference.equip_requirements.berserk_level = NonZeroU8::new(lowest);
        item.reference = Box::leak(Box::new(reference));
        let ask = |draft: &mut Draft, level, berserk| {
            plan(draft, &using(&item, 17), level, BerserkLevel(berserk), false, &Boosters::default(), NOW)
        };
        for berserk in 0..lowest {
            let mut unpaid = draft(item);
            assert_eq!(ask(&mut unpaid, 110, berserk), Err(0x18F7));
            assert!(left(&unpaid) == 2 && unpaid.progress.is_none(), "nothing is taken");
        }
        assert_eq!(ask(&mut draft(item), 94, 6), Err(codes::LEVEL_TOO_LOW));
        for berserk in [lowest, 6] {
            assert!(ask(&mut draft(item), 95, berserk).is_ok());
        }
    }
}

/// No other item of the client asks for a berserk level.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_items_with_a_berserk_level() {
    let media = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(media, crate::world::BLOWFISH_KEY).unwrap();
    WorldData::load_data_from(&media).unwrap();
    let mut asking: Vec<_> = WorldData::items()
        .iter()
        .filter_map(|item| Some((item.common.ref_id, item.equip_requirements.berserk_level?.get())))
        .collect();
    asking.sort_unstable();
    assert_eq!(asking, [(23448, 1), (23449, 2), (23450, 3), (23451, 4)]);
}

#[test]
fn a_resurrection_scroll_is_for_the_dead() {
    let item = made(3782, RESURRECTION, [-1, 100, 60, 90], 0, 0);
    // The client sets the high bit of the slot for this type (00888273).
    let request = ItemUseRequest { slot: 0x91, type_id: [0x31, 0x0C, 0x0D, 0x06], extra: vec![] };
    let mut alive = draft(item);
    assert!(claims_item_use(&alive.inventory, &request));
    let ask = |draft: &mut Draft, dead| plan(draft, &request, 20, BerserkLevel(0), dead, &Boosters::default(), NOW);
    assert_eq!(ask(&mut alive, false), Err(codes::ONLY_FOR_THE_DEAD));
    assert_eq!(left(&alive), 2);
    let mut dead = draft(item);
    let used = ItemUseResponse::Success { slot: 17, remaining_amount: 1, type_id: request.type_id };
    assert_eq!(ask(&mut dead, true), Ok(Reply::Rise { used, experience: 60 }));
    assert!(left(&dead) == 1 && dead.progress.is_none());
}

/// From the bytes of the client to the payment. For a dead player the client sends this item and no
/// other: the slot with its high bit, the item word with its flags, nothing more (00C92034, 008881E3).
#[test]
fn the_request_of_a_dead_player_reaches_the_scroll() {
    use crate::comp::net::LastAction;
    use crate::persistence::{ProgressionWrites, VitalWrites};
    use silkroad_protocol::inventory::ItemUseResponse;
    use silkroad_game_base::ChangeTracked;
    use skrillax_packet::{SerdeContext, TryFromPacket};
    let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
    let _guard = runtime.enter();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut app = App::new();
    app.init_resource::<Time<bevy::time::Real>>()
        .init_resource::<Time>()
        .init_resource::<GameConfig>()
        .init_resource::<crate::game::inventory::checkout::Pending>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<VitalWrites>()
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .add_message::<crate::event::ClientDisconnectedEvent>()
        .add_message::<PlayerInputEvent<ItemUseRequest>>()
        .add_systems(Update, (crate::input::read_packets, use_scroll).chain());
    let bytes = [0x91, 0x31, 0x0C, 0x0D, 0x06];
    let (read, request) = ItemUseRequest::try_deserialize(&bytes, &SerdeContext::default()).unwrap();
    assert_eq!((read, request.slot, request.extra.len()), (5, 0x91, 0));
    let scroll = made(3782, RESURRECTION, [-1, 100, 60, 90], 0, 0);
    let booster = made(1, BOOSTER, [3600, 1, 100, 0], 0, 0);
    // Paid, or the code of the refusal, or no answer. What counts is the item, not the word.
    for (item, dead, travelling, paid, answer) in [
        (scroll, true, false, true, None),
        (scroll, true, true, false, None),
        (scroll, false, false, false, Some(codes::ONLY_FOR_THE_DEAD)),
        (booster, true, false, false, None),
        (booster, false, false, false, Some(codes::INVALID_ITEM)),
    ] {
        let (player, peer) = crate::chat::fixture::join(&mut app, 1, "Fallen");
        let mut bag = PlayerInventory::for_test(20);
        let slot = bag.slot_from_raw(17).unwrap();
        bag.set_item(slot, item).unwrap();
        bag.changes();
        let mut health = Health::new(100);
        if dead {
            health.current_health = 0;
        }
        let parts = (bag, health, GoldPouch::new(0), Leveled::new(20, 20), Boosters::default());
        app.world_mut().entity_mut(player).insert((parts, LastAction(std::time::Instant::now())));
        if travelling {
            app.world_mut().entity_mut(player).insert(crate::game::recovery::Recovery::for_test());
        }
        assert!(peer.push(request.clone()));
        app.update();
        let seen = crate::chat::fixture::received::<ItemUseResponse>(&peer);
        let refused = seen.iter().map(|reply| match reply {
            ItemUseResponse::Failure { error_code } => *error_code,
            other => panic!("too early: {other:?}"),
        });
        assert_eq!(refused.collect::<Vec<_>>(), Vec::from_iter(answer), "dead {dead}");
        assert_eq!(app.world().get::<PlayerInventory>(player).unwrap().busy(), paid, "dead {dead}");
        app.world_mut().despawn(player);
    }
}

#[test]
fn only_kills_give_more() {
    let mut app = App::new();
    app.insert_resource(GameConfig { max_level: 20, ..Default::default() })
        .add_message::<ReceiveExperienceEvent>()
        .add_message::<LevelUpEvent>()
        .add_systems(Update, receive_experience);
    let mut boosters = Boosters::default();
    let until = current_unix_ms() + 60_000;
    boosters.start(vec![Boost { budget:Default::default(),kind: Kind::SkillExperience, item: 1, percent: 100, refills: 0, until }]);
    let of = |entity| EntityReference(entity, GameEntity { unique_id: 1, ref_id: 1 });
    let monster = app.world_mut().spawn_empty().id();
    let player =
        app.world_mut().spawn((Leveled::new(20, 20), Experienced::new(0, 0), SP::new(0), boosters)).id();
    let mut gain = |source: Option<Entity>| {
        let before = app.world().get::<SP>(player).unwrap().current();
        app.world_mut().write_message(ReceiveExperienceEvent {
            source: source.map(of),
            target: of(player),
            exp: 0,
            sp: 4000,
        });
        app.update();
        app.world().get::<SP>(player).unwrap().current() - before
    };
    assert_eq!((gain(None), gain(Some(monster))), (10, 20));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn every_scroll_of_the_client_data_is_understood() {
    let items = crate::world::packed_test_items();
    let find = |id| items.find_id(id);
    let count = |kind: TypeId, understood: bool| {
        items
            .iter()
            .filter(|item| item.common.service && item.common.type_id == kind)
            .filter(|item| effects(item, find, NOW).is_empty() != understood)
            .count()
    };
    assert_eq!((count(BOOSTER, true), count(BOOSTER, false)), (66, 0));
    assert_eq!((count(EFFECT, true), count(EFFECT, false)), (30, 0));
    for (package, parts) in PACKAGES {
        let item = find(package).unwrap();
        assert!(item.common.type_id == PACKAGE && item.common.service);
        let boosts = effects(item, find, NOW);
        assert_eq!(boosts.iter().map(|b| b.item).collect::<Vec<_>>(), parts);
        let kinds: &[Kind] = if parts.len() == 1 { &[Kind::Berserk] } else { &[Kind::Experience, Kind::SkillExperience] };
        assert_eq!(boosts.iter().map(|b| b.kind).collect::<Vec<_>>(), kinds);
        assert!(boosts.iter().all(|b| b.until == NOW + item.params[0] as i64 * 1000));
        // The icon shows only with this flag (00E04C06). The longer berserk has none.
        let flag = if parts.len() == 1 { -1 } else { 1 };
        assert!(parts.iter().all(|&part| find(part).unwrap().params[3] == flag), "{package}");
    }
    let seconds = |package| effects(find(package).unwrap(), find, NOW)[0].percent;
    assert_eq!([23448, 23449, 23450, 23451].map(seconds), [5, 8, 11, 14]);
    assert!(items.iter().flat_map(|item| effects(item, find, NOW)).all(|b| (b.refills == 1) == b.package().is_some()
        || find(b.item).unwrap().common.type_id == EFFECT));
    let potion = find(REFILL).unwrap();
    assert!(potion.common.type_id == TypeId(3, 3, 1, 8));
    assert_eq!((potion.params[0], potion.params[1]), (5, 1_200_000));
    let span = |id| find(id).map(|item| (item.required_level.map(|l| l.get()), item.equip_requirements.up_to.map(|l| l.get())));
    assert_eq!(span(41359), Some((Some(1), Some(49))));
    assert_eq!(span(41360), Some((Some(50), Some(100))));
    assert_eq!(span(33967).and_then(|(_, highest)| highest), None);
}

#[tokio::test]
#[ignore = "requires a local PostgreSQL connection, uses only temporary tables"]
async fn the_database_keeps_a_running_scroll() -> Result<(), sqlx::Error> {
    let pool = sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE TEMP TABLE character_boosters(character_id int, kind smallint, item_ref_id int, percent int,
         expires_at_ms bigint, refills smallint, ticket_day bigint default 0,ticket_spent bigint default 0,ticket_carry bigint default 0,ticket_hit bigint default 0, PRIMARY KEY(character_id, kind))",
    )
    .execute(&mut *tx)
    .await?;
    let boost = |kind, item, until| Boost { budget:Default::default(),kind, item, percent: 100, refills: 0, until };
    let first = boost(Kind::Experience, 1, NOW + 1000);
    assert!(first.write(&mut tx, 1, NOW).await?);
    assert!(!boost(Kind::Experience, 2, NOW + 9000).write(&mut tx, 1, NOW).await?, "it still runs");
    assert!(boost(Kind::SkillExperience, 3, NOW + 9000).write(&mut tx, 1, NOW).await?);
    assert!(boost(Kind::Experience, 1, NOW + 9000).write(&mut tx, 2, NOW).await?);
    let query = "SELECT kind, item_ref_id, percent, refills, expires_at_ms, ticket_day,ticket_spent,ticket_carry,ticket_hit FROM character_boosters WHERE character_id = 1 AND kind = 1";
    let row = sqlx::query_as(query).fetch_one(&mut *tx).await?;
    assert_eq!(Boost::stored(row), Some(first));
    let later = boost(Kind::Experience, 2, NOW + 9000);
    assert!(later.write(&mut tx, 1, NOW + 1000).await?, "it is over");
    assert_eq!(Boost::stored(sqlx::query_as(query).fetch_one(&mut *tx).await?), Some(later));
    // The potion of the energy of life is there once, and only while the package runs.
    let energy = Boost { budget:Default::default(),kind: Kind::Berserk, item: 23442, percent: 5, refills: 1, until: NOW + 1000 };
    assert!(!write_refill(&mut tx, 1, NOW).await?, "no package");
    assert!(energy.write(&mut tx, 1, NOW).await?);
    assert!(!write_refill(&mut tx, 1, NOW + 1000).await?, "it is over");
    assert!(!write_refill(&mut tx, 2, NOW).await?, "somebody else");
    assert!(write_refill(&mut tx, 1, NOW).await?);
    assert!(!write_refill(&mut tx, 1, NOW).await?, "taken");
    let appearance = boost(Kind::BerserkLook, 41201, NOW + 3600000);
    assert!(appearance.write(&mut tx, 1, NOW).await?);
    let renewed = Boost { until: appearance.until + 60_000, ..appearance };
    assert!(renewed.write(&mut tx, 1, NOW + 60_000).await?);
    assert!(!look::remove(&mut tx, 1, appearance).await?);
    let replacement = Boost { item: 41202, until: renewed.until + 1000, ..renewed };
    assert!(replacement.write(&mut tx, 1, NOW + 61_000).await?);
    assert!(!look::remove(&mut tx, 1, renewed).await?);
    let look_query = query.replace("kind = 1", "kind = 7");
    let saved = sqlx::query_as(&look_query).fetch_one(&mut *tx).await?;
    assert_eq!(Boost::stored(saved), Some(replacement));
    assert!(!look::remove(&mut tx, 2, replacement).await?);
    assert!(look::remove(&mut tx, 1, replacement).await?);
    assert!(!look::remove(&mut tx, 1, replacement).await?);
    tx.rollback().await
}

#[test]
fn the_energy_of_life_lends_one_potion() {
    let energy = Boost { budget:Default::default(),kind: Kind::Berserk, item: 23442, percent: 5, refills: 1, until: NOW + 1000 };
    let mut running = Boosters::default();
    let ask = |running: &Boosters, package, item, points, now| refill(running, &UseLentItem { package, item }, points, now);
    assert_eq!(ask(&running, 23448, REFILL, 0, NOW), Err(codes::INVALID_ITEM), "nothing runs");
    running.start(vec![energy]);
    assert_eq!(ask(&running, 23448, REFILL, 4, NOW), Ok(Progress::Berserk { from: 4, lent: true }));
    for (package, item, points, now, code) in [
        (23449, REFILL, 0, NOW, codes::INVALID_ITEM),
        (23448, 23442, 0, NOW, codes::INVALID_ITEM),
        (23448, REFILL, 0, NOW + 1000, codes::INVALID_ITEM),
        (23448, REFILL, 5, NOW, codes::NOT_NOW),
    ] {
        assert_eq!(ask(&running, package, item, points, now), Err(code));
    }
    running.spend_refill();
    assert_eq!(ask(&running, 23448, REFILL, 0, NOW), Err(codes::NOT_NOW));
    assert_eq!(running.longer_berserk(NOW).as_secs(), 5, "the longer berserk stays");
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn the_client_hears_of_the_package_and_its_potion() {
    let effect = crate::world::packed_test_items().find_id(23442).unwrap();
    let (connection, peer) = skrillax_server::Connection::detached();
    let client = Client(connection);
    let energy = Boost { budget:Default::default(),kind: Kind::Berserk, item: 23442, percent: 5, refills: 1, until: NOW + 60_000 };
    show(&energy, effect, NOW, &client);
    let gone = LentItemEnded { package: 23448, item: REFILL };
    assert_eq!(peer.sent().unwrap().as_packet::<LentItemEnded>(), Some(&gone));
    let entry = LentItem { package: 23448, seconds: 60, item: REFILL, uses: 1 };
    assert_eq!(peer.sent().unwrap().as_packet::<LentItem>(), Some(&entry));
    let letters = 0x0070_6874;
    let started = ItemEffectStarted { job: 0, item: 23442, effect: letters, value: 5, seconds: 60 };
    assert_eq!(peer.sent().unwrap().as_packet::<ItemEffectStarted>(), Some(&started));
    show(&energy, effect, NOW + 60_000, &client);
    assert_eq!(peer.sent().unwrap().as_packet::<LentItemEnded>(), Some(&gone));
    let ended = ItemEffectEnded { job: 0, item: 23442, effect: letters };
    assert_eq!(peer.sent().unwrap().as_packet::<ItemEffectEnded>(), Some(&ended));
    assert!(peer.sent().is_none());
}

#[test]
fn berserk_lasts_longer_only_while_the_effect_runs() {
    use crate::agent::component::{Agent, MovementState};
    use crate::comp::status::ActiveStatusEffects;
    use crate::persistence::ProgressionWrites;
    use silkroad_protocol::world::BerserkRequest;
    use std::time::Duration;
    let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
    let _guard = runtime.enter();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<crate::sync::SynchronizationCollector>()
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .add_message::<crate::event::EntityDeath>()
        .add_message::<PlayerInputEvent<BerserkRequest>>()
        .add_systems(Update, crate::game::hwan::update);
    let now = current_unix_ms();
    let boost = |until| Boost { budget:Default::default(),kind: Kind::Berserk, item: 23445, percent: 14, refills: 1, until };
    for (index, (until, seconds)) in [(None, 60), (Some(now + 3_600_000), 74), (Some(now - 1), 60)].into_iter().enumerate() {
        let (player, _peer) = crate::chat::fixture::join(&mut app, index as u32 + 1, &format!("Rage{index}"));
        let mut running = Boosters::default();
        running.start(until.map(boost).into_iter().collect());
        app.world_mut().entity_mut(player).insert((
            (Health::new(100), ActiveStatusEffects::default(), MovementState::default_player()),
            (Agent::default(), Leveled::new(95, 95), running, GameEntity { unique_id: index as u32 + 1, ref_id: 1907 }),
        ));
        app.world_mut().get_mut::<Player>(player).unwrap().character.berserk_points = 5;
        app.world_mut().write_message(PlayerInputEvent::new(player, BerserkRequest(1)));
        app.update();
        let started = app.world().resource::<Time>().elapsed();
        let end = app.world().get::<ActiveStatusEffects>(player).unwrap().frenzy_until;
        assert_eq!(end, Some(started + Duration::from_secs(seconds)), "{until:?}");
    }
}

/// The ghosts of a quest bell are giants, and a bell never runs out.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to the 1.696 Media.pk2"]
fn a_ghost_of_a_quest_bell_gives_no_berserk_points() {
    use crate::agent::component::{Agent, MovementState};
    use crate::comp::monster::{Monster, SpawnedBy};
    use crate::comp::status::ActiveStatusEffects;
    use crate::comp::EntityReference;
    use crate::event::EntityDeath;
    use crate::persistence::ProgressionWrites;
    use silkroad_definitions::rarity::EntityRarityType;
    use silkroad_protocol::world::BerserkRequest;
    let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
    crate::world::WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap()).unwrap();
    let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
    let _guard = runtime.enter();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<crate::sync::SynchronizationCollector>()
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .add_message::<EntityDeath>()
        .add_message::<PlayerInputEvent<BerserkRequest>>()
        .add_systems(Update, crate::game::hwan::update);
    let (player, _peer) = crate::chat::fixture::join(&mut app, 1, "Bell");
    let actor = GameEntity { unique_id: 1, ref_id: 1907 };
    app.world_mut().entity_mut(player).insert((
        (Health::new(100), ActiveStatusEffects::default(), MovementState::default_player()),
        (Agent::default(), Leveled::new(95, 95), Boosters::default(), actor),
    ));
    for (by, earns) in [(SpawnedBy::Quest(1), false), (SpawnedBy::None, true)] {
        let body = GameEntity { unique_id: 9, ref_id: 23475 };
        for _ in 0..200 {
            let giant = Monster { target: None, rarity: EntityRarityType::Giant.into() };
            let ghost = app.world_mut().spawn((giant, body, by)).id();
            let death = EntityDeath { died: EntityReference(ghost, body), killer: Some(EntityReference(player, actor)) };
            app.world_mut().write_message(death);
            app.update();
        }
        assert_eq!(app.world().get::<Player>(player).unwrap().character.berserk_points > 0, earns);
    }
}
