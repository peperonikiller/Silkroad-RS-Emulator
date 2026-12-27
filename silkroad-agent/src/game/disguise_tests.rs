use super::*;
use crate::game::arena::Contestant;
use crate::comp::{damage::DamageReceiver, visibility::Visibility, Health, Mana};
use crate::event::SkillDefinition;
use crate::game::status::tests::dummy_skill;
use silkroad_data::skilldata::{SkillParam, SkillType};
use silkroad_protocol::world::BuffAdded;
use skrillax_server::{Connection, DetachedPeer};
use std::time::Duration;

fn skill(kind: u32, id: u32) -> &'static RefSkillData {
    let tag = |tag: &str, values: &[u32]| SkillParam::Extension { tag: tag.into(), values: values.to_vec() };
    let mut skill = dummy_skill(SkillType::Action, vec![
        SkillParam::Duration(60_000), tag("msch", &[kind, 60]), tag("skc", &[0, 2, 0]),
    ]);
    (skill.ref_id, skill.group) = (id, id);
    Box::leak(Box::new(skill))
}

fn field() -> App {
    let mut app = App::new();
    app.init_resource::<Time>().init_resource::<ActionIdCounter>().init_resource::<SynchronizationCollector>()
        .add_message::<DamageReceiveEvent>().add_message::<Finished>()
        .add_systems(Update, (finish, copy, collect, catch_up).chain())
        .add_systems(PostUpdate, crate::sync::synchronize_updates);
    app
}

fn join(app: &mut App, uid: u32) -> (Entity, DetachedPeer) {
    let (connection, peer) = Connection::detached();
    let id = GameEntity { unique_id: uid, ref_id: 1900 + uid };
    let entity = app.world_mut().spawn((
        (Client(connection), Player::for_test("player"), id, Leveled::new(50, 0), Health::new(100), Mana::with_max(100)),
        (ActiveStatusEffects::default(), PlayerInventory::for_test(20), Visibility::with_radius(500.)),
        DamageReceiver::default(),
    )).id();
    (entity, peer)
}

fn buffs(app: &App, who: Entity) -> usize {
    app.world().get::<ActiveStatusEffects>(who).unwrap().buffs.len()
}

fn shown(app: &App, who: Entity) -> Option<Look> {
    app.world().get::<Disguise>(who)?.shown(app.world().get(who))
}

fn wear(app: &mut App, who: Entity, uid: u32, monster: u32) {
    let skill = skill(MONSTER, 7126);
    let mut queue = bevy::ecs::world::CommandQueue::default();
    app.world_mut().resource_scope(|world, ids: Mut<ActionIdCounter>| {
        world.resource_scope(|world, collector: Mut<SynchronizationCollector>| {
            let mut status = std::mem::take(&mut *world.get_mut::<ActiveStatusEffects>(who).unwrap());
            become_monster((who, uid), (skill, monster), &mut status, &ids, &collector, &mut Commands::new(&mut queue, world));
            *world.get_mut::<ActiveStatusEffects>(who).unwrap() = status;
        });
    });
    queue.apply(app.world_mut());
}

fn strike(app: &mut App, who: Entity, uid: u32, blow: &'static RefSkillData, origin: DamageOrigin) {
    let source = EntityReference(who, GameEntity { unique_id: uid, ref_id: 1900 + uid });
    app.world_mut().write_message(DamageReceiveEvent {
        primary: source, source, target: source,
        attack: SkillDefinition { origin, skill: blow, instance: 1, prepared: false },
        hits: vec![], threat_pct: 100,
    });
    app.update();
}

#[test]
fn an_essence_tells_the_buff_and_then_the_look() {
    let mut app = field();
    let (player, peer) = join(&mut app, 1);
    wear(&mut app, player, 1, 1933);
    app.update();
    let packets: Vec<_> = std::iter::from_fn(|| peer.sent()).collect();
    assert_eq!(packets.len(), 2);
    assert!(packets[0].as_packet::<BuffAdded>().is_some());
    let look = Look { model: 1933, person: None };
    assert_eq!(*packets[1].as_packet::<LookChanged>().unwrap(), LookChanged { entity: 1, look: look.clone() });
    // Whoever comes later finds it in the spawn, as long as the buff runs.
    assert_eq!(shown(&app, player), Some(look));
    let status = app.world().get::<ActiveStatusEffects>(player).unwrap();
    assert!(is_monster(status) && essence_refused(status));
    assert!(matches!(skill_refusal(status, skill(COPY, 5)), Some(Error::Transformed)));
    assert!(matches!(skill_refusal(status, Box::leak(Box::new(dummy_skill(SkillType::Action, vec![])))), Some(Error::Transformed)));
    // A loading screen ends it.
    app.world_mut().entity_mut(player).insert(Recovery::for_test());
    app.update();
    // The own client gets its remaining buffs anew when it has loaded.
    assert!(peer.sent().is_none());
    assert_eq!((buffs(&app, player), shown(&app, player)), (0, None));
}

#[test]
fn a_viewer_on_a_loading_screen_gets_the_look_afterwards() {
    let mut app = field();
    let ((player, _own), (viewer, peer)) = (join(&mut app, 1), join(&mut app, 2));
    let seen = |uid, entity| EntityReference(entity, GameEntity { unique_id: uid, ref_id: 1900 + uid });
    app.world_mut().get_mut::<Visibility>(viewer).unwrap().entities_in_radius.insert(seen(1, player));
    app.world_mut().get_mut::<Visibility>(player).unwrap().entities_in_radius.insert(seen(2, viewer));
    let mut state = |app: &mut App, state| {
        app.world_mut().get_mut::<Player>(viewer).unwrap().character.state = state;
        app.update();
        std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.as_packet::<LookChanged>().map(|change| change.look.model)).collect::<Vec<_>>()
    };
    assert!(state(&mut app, SpawningState::Loading).is_empty());
    wear(&mut app, player, 1, 1933);
    assert!(state(&mut app, SpawningState::Loading).is_empty());
    assert_eq!(state(&mut app, SpawningState::Finished), [1933]);
    assert!(state(&mut app, SpawningState::Finished).is_empty(), "once");
    // A look that is over by then never comes, and one afterwards comes at once.
    state(&mut app, SpawningState::Loading);
    app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().buffs.clear();
    assert!(state(&mut app, SpawningState::Finished).is_empty());
    wear(&mut app, player, 1, 1933);
    assert_eq!(state(&mut app, SpawningState::Finished), [1933]);
}

#[test]
fn damage_buffs_rest_while_a_player_is_a_monster() {
    let mut app = field();
    let (player, _peer) = join(&mut app, 1);
    let with = |pct| {
        let mut buff = build_skill_buff(&dummy_skill(SkillType::Action, vec![SkillParam::Duration(9)]), 77, 0, 0);
        buff.mods.phy_atk_pct = pct;
        buff
    };
    app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().buffs.extend([with(30.), with(-10.)]);
    let attack = |app: &App| app.world().get::<ActiveStatusEffects>(player).unwrap().aggregate_modifiers().phy_atk_pct;
    assert_eq!(attack(&app), 20.);
    wear(&mut app, player, 1, 1933);
    assert_eq!(attack(&app), -10.);
}

#[test]
fn a_copy_shows_what_the_spawn_shows_and_ends_with_a_skill() {
    let mut app = field();
    let ((player, own), (model, theirs), (third, _)) = (join(&mut app, 1), join(&mut app, 2), join(&mut app, 3));
    let copy = skill(COPY, 8006);
    app.world_mut().write_message(Finished::Copy { caster: player, target: model, skill: copy });
    app.update();
    let scale = app.world().get::<Player>(model).unwrap().character.scale;
    let look = Look { model: 1902, person: Some(CopiedBody { scale, items: vec![] }) };
    assert_eq!(shown(&app, player), Some(look.clone()));
    assert!(own.sent().unwrap().as_packet::<BuffAdded>().is_some());
    assert_eq!(own.sent().unwrap().as_packet::<LookChanged>().unwrap().look, look);
    assert!(theirs.sent().is_none(), "nobody near sees it, and the model gets no notice");
    // A copy of the copy shows the same and not the player behind it.
    app.world_mut().write_message(Finished::Copy { caster: third, target: player, skill: copy });
    app.update();
    assert_eq!(shown(&app, third), Some(look));
    let mut blow = dummy_skill(SkillType::Action, vec![]);
    blow.id = "SKILL_CH_SWORD_BASE_01".into();
    let blow: &'static _ = Box::leak(Box::new(blow));
    let cast: &'static _ = Box::leak(Box::new(dummy_skill(SkillType::Action, vec![])));
    strike(&mut app, player, 1, blow, DamageOrigin::Direct);
    assert_eq!(buffs(&app, player), 1, "a plain blow is no skill");
    strike(&mut app, player, 1, cast, DamageOrigin::Direct);
    assert_eq!((buffs(&app, player), shown(&app, player)), (0, None));
}

#[test]
fn an_illusion_stays_through_a_teleport_and_ends_with_a_skill() {
    let mut app = field();
    let (player, _peer) = join(&mut app, 1);
    let illusion = skill(ILLUSION, 9452);
    let mut buff = build_skill_buff(illusion, 9, 0, 0);
    buff.origin.skill = Some(illusion);
    app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().buffs.push(buff);
    app.world_mut().entity_mut(player).insert(Recovery::for_test());
    app.update();
    assert_eq!(buffs(&app, player), 1);
    let mut status = app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap();
    assert!(is_disguised(&status) && !is_monster(&status));
    used_a_skill(player, &mut status, &SynchronizationCollector::default());
    assert_eq!(buffs(&app, player), 0);
}

fn in_the_arena() -> Contestant {
    Contestant::for_test(crate::game::companions::tests::place(1_000.))
}

/// No text lets a disguise into a fight that its skill may not start in.
#[test]
fn a_cape_an_arena_and_an_outfit_end_a_copy_and_a_monster_but_no_illusion() {
    use silkroad_protocol::world::SingleBuffRemoved;
    for kind in [MONSTER, COPY, ILLUSION] {
        for case in ["cape", "arena", "outfit"] {
            let mut app = field();
            let (player, peer) = join(&mut app, 1);
            let changing = skill(kind, 7);
            let mut buff = build_skill_buff(changing, 9, 0, 0);
            buff.origin.skill = Some(changing);
            app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().buffs.push(buff);
            app.world_mut().entity_mut(player).insert(FreePvp::default());
            app.update();
            assert_eq!(buffs(&app, player), 1);
            match case {
                "cape" => { app.world_mut().entity_mut(player).insert(FreePvp::in_team(1)); },
                "arena" => { app.world_mut().entity_mut(player).insert(in_the_arena()); },
                _ => crate::game::jobs::dress_for_test(app.world_mut(), player, 3),
            }
            app.update();
            let ends = usize::from(kind != ILLUSION);
            let told = std::iter::from_fn(|| peer.sent())
                .filter(|packet| packet.as_packet::<SingleBuffRemoved>().is_some_and(|end| end.token == 9)).count();
            assert_eq!((buffs(&app, player), told), (1 - ends, ends), "{kind} {case}");
        }
    }
}

#[test]
fn some_players_cannot_be_copied() {
    use bevy::ecs::system::RunSystemOnce;
    let mut app = field();
    let ((player, _a), (model, _b)) = (join(&mut app, 1), join(&mut app, 2));
    let ask = |app: &mut App| app.world_mut().run_system_once(move |models: Models, statuses: Query<&ActiveStatusEffects>| {
        models.copy_refusal(skill(COPY, 8006), player, (model, statuses.get(model).unwrap()))
    }).unwrap();
    assert!(ask(&mut app).is_none());
    app.world_mut().entity_mut(model).insert(Leveled::new(61, 0));
    assert!(matches!(ask(&mut app), Some(Error::TargetLevel)));
    app.world_mut().entity_mut(model).insert(Leveled::new(60, 0));
    for who in [player, model] {
        app.world_mut().entity_mut(who).insert(FreePvp::in_team(1));
        assert!(matches!(ask(&mut app), Some(Error::Conflict)));
        app.world_mut().entity_mut(who).remove::<FreePvp>();
        app.world_mut().entity_mut(who).insert(in_the_arena());
        assert!(matches!(ask(&mut app), Some(Error::Conflict)));
        app.world_mut().entity_mut(who).remove::<Contestant>();
    }
    wear(&mut app, model, 2, 1933);
    assert!(matches!(ask(&mut app), Some(Error::InvalidTarget)));
}

/// The request of the client: the essence is spent, a skill that was on its way
/// is dropped, and a second essence is refused and kept.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_essence_changes_its_user_and_drops_the_running_skill() {
    use crate::agent::{component::Agent, goal::{AgentGoal, GoalTracker}, state::AgentStateQueue};
    use crate::comp::{exp::SP, player::Buffed};
    use crate::game::companions::tests::Game;
    use crate::game::inventory::{checkout, handle_item_use_input};
    use crate::input::PlayerInputEvent;
    use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
    WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap()).unwrap();
    let mut game = Game::bare();
    game.app
        .insert_resource(crate::config::GameConfig { max_level: 100, ..default() })
        .insert_resource(crate::ext::Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .init_resource::<ActionIdCounter>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<checkout::Pending>()
        .init_resource::<Time<Real>>()
        .add_systems(Update, handle_item_use_input)
        .add_systems(PostUpdate, crate::sync::synchronize_updates);
    let reference = WorldData::items().find_id(10364).unwrap();
    let monster = WorldData::characters().iter().find(|data| data.common.id == "MOB_CH_MANGNYANG").unwrap().common.ref_id;
    let horse = WorldData::items().iter().find(|item| item.common.service
        && item.linked_skill.as_deref().is_some_and(|code| code.starts_with("COS_C_HORSE"))
        && item.required_level.is_none_or(|level| level.get() <= 20)).unwrap();
    let (player, peer) = game.join(1, &[(17, essence_of(reference, monster)), (18, essence_of(reference, monster)),
        (19, Item { variance: None, ..essence_of(horse, 0) })]);
    let mut goals = GoalTracker::default();
    goals.switch_goal(AgentGoal::attacking_with(player, WorldData::skills().find_id(8997).unwrap()));
    game.app.world_mut().entity_mut(player).insert((
        (Mana::with_max(100), ActiveStatusEffects::default(), Agent::default(), SP::new(0)),
        (Buffed::default(), goals, AgentStateQueue::default(), DamageReceiver::default()),
    ));
    let ask = |game: &mut Game, slot, reference: &RefItemData| {
        let input = ItemUseRequest { slot, type_id: reference.common.type_id.to_packed_le_bytes(), extra: vec![] };
        game.app.world_mut().write_message(PlayerInputEvent::new(player, input));
        game.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(3_600));
        game.app.update();
        let (mut answers, mut looks) = (vec![], vec![]);
        while let Some(packet) = peer.sent() {
            match packet.as_packet::<ItemUseResponse>() {
                Some(ItemUseResponse::Success { remaining_amount, .. }) => answers.push(Ok(*remaining_amount)),
                Some(ItemUseResponse::Failure { error_code }) => answers.push(Err(*error_code)),
                None => looks.extend(packet.as_packet::<LookChanged>().map(|change| change.look.model)),
            }
        }
        (answers, looks)
    };
    // The rules of Duplicate, and the item is kept.
    for case in ["cape", "arena", "outfit"] {
        match case {
            "cape" => { game.app.world_mut().entity_mut(player).insert(FreePvp::in_team(1)); },
            "arena" => { game.app.world_mut().entity_mut(player).insert(in_the_arena()); },
            _ => crate::game::jobs::dress_for_test(game.app.world_mut(), player, 3),
        }
        assert_eq!(ask(&mut game, 17, reference), (vec![Err(0x187A)], vec![]), "{case}");
        game.app.world_mut().entity_mut(player).remove::<(FreePvp, Contestant, crate::game::jobs::Career)>();
    }
    assert_eq!(ask(&mut game, 17, reference), (vec![Ok(0)], vec![monster]));
    assert_eq!(ask(&mut game, 18, reference), (vec![Err(ITEM_REFUSED)], vec![]));
    let world = game.app.world();
    assert!(!world.get::<GoalTracker>(player).unwrap().has_goal());
    let status = world.get::<ActiveStatusEffects>(player).unwrap();
    assert_eq!((status.buffs.len(), status.buffs[0].skill_id, status.buffs[0].remaining_ms), (1, 7126, 900_000));
    #[cfg(feature = "riding-horses")]
    {
        assert_eq!(ask(&mut game, 19, horse), (vec![Err(ITEM_REFUSED)], vec![]), "a monster calls no horse");
        game.app.world_mut().entity_mut(player).insert(ActiveStatusEffects::default());
        assert_eq!(ask(&mut game, 19, horse), (vec![Ok(0)], vec![]));
    }
    let world = game.app.world();
    let bag = world.get::<PlayerInventory>(player).unwrap();
    assert_eq!(bag.items().filter(|(_, item)| item.reference.common.ref_id == 10364).count(), 1);
}

/// Like a guild war: name and guild stay to be seen, so everybody knows the side.
#[test]
fn a_fortress_war_ends_no_look() {
    use crate::game::contest::{ContestKind, Contests, Side};
    for kind in [MONSTER, COPY, ILLUSION] {
        let mut app = field();
        let (player, _peer) = join(&mut app, 1);
        let changing = skill(kind, 7);
        let mut buff = build_skill_buff(changing, 9, 0, 0);
        buff.origin.skill = Some(changing);
        app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().buffs.push(buff);
        let mut contests = Contests::default();
        contests.join(Side { kind: ContestKind::Fortress, id: 6, side: 9 });
        app.world_mut().entity_mut(player).insert(contests);
        app.update();
        assert_eq!(buffs(&app, player), 1, "{kind}");
    }
}
