use super::*;
use crate::chat::fixture::received;
use crate::comp::Health;
use crate::comp::visibility::Visibility;
use crate::config::GameConfig;
use crate::game::instance::data::{self, ARENAS};
use silkroad_protocol::dungeon::FormEnded;
use skrillax_server::{Connection, DetachedPeer};

fn skill(code: &str) -> &'static RefSkillData {
    WorldData::skills().find_code(code).unwrap_or_else(|| panic!("{code}"))
}

struct Game(App);

impl Game {
    fn new() -> Self {
        let media = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
        WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(media, "169841").unwrap()).unwrap();
        let mut app = App::new();
        app.insert_resource(GameConfig::default())
            .init_resource::<Time>()
            .init_resource::<Time<Real>>()
            .init_resource::<Instances>()
            .init_resource::<ActionIdCounter>()
            .init_resource::<SynchronizationCollector>()
            .add_message::<PlayerInputEvent<MorphRequest>>()
            .add_message::<crate::event::DamageReceiveEvent>()
            .add_systems(Update, requests);
        disguise::install(&mut app);
        Self(app)
    }

    fn here(&self, copy: u32) -> Position {
        let place = data::entrance();
        place.inside(crate::comp::pos::Copied::new(copy.try_into().unwrap(), place.position()))
    }

    fn join(&mut self, uid: u32, at: Position) -> (Entity, DetachedPeer) {
        let (connection, peer) = Connection::detached();
        let mut player = Player::for_test("Visitor");
        player.character.state = SpawningState::Finished;
        let entity = self.0.world_mut().spawn((
            (Client(connection), player, GameEntity { unique_id: uid, ref_id: 1907 }, at, Health::new(100)),
            (ActiveStatusEffects::default(), GoalTracker::default(), Visibility::with_radius(500.)),
        ));
        (entity.id(), peer)
    }
}

/// Needs the skills and characters of the game.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn every_stone_has_a_form_with_two_attacks() {
    let _game = Game::new();
    for stone in 40427..=40442 {
        let buff = buff_of(stone).unwrap_or_else(|| panic!("{stone}"));
        let status = disguise::form_for_test(buff);
        let lasts = buff.params.iter().any(|param| matches!(param, silkroad_data::skilldata::SkillParam::Duration(900_000)));
        assert!(disguise::is_monster(&status) && lasts, "{stone}");
        let code = &WorldData::characters().find_id(stone).unwrap().common.id;
        let family = code.strip_prefix("NPC_MUHAN_CHANGE_").unwrap();
        let (rest, letter) = family.rsplit_once('_').unwrap();
        let (group, level) = rest.split_once('_').unwrap();
        for number in 1..=2 {
            let own = skill(&format!("SKILL_MUHAN_{group}_{letter}_{level}_ATTACK0{number}"));
            assert!(!disguise::forbids(&status, own) && own.group != 0, "{}", own.id);
        }
        let other = if level == "75" { "85" } else { "75" };
        assert!(disguise::forbids(&status, skill(&format!("SKILL_MUHAN_{group}_{letter}_{other}_ATTACK01"))));
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn a_stone_changes_its_visitor_once_and_only_in_the_battle() {
    let mut game = Game::new();
    let copy = super::super::tests::open_battlefield(&mut game.0, &ARENAS[0]);
    let here = game.here(copy);
    let stone = game.0.world_mut().spawn(crate::comp::npc::NpcBundle::in_copy(
        900, 40427, 0, 0, crate::agent::component::Agent::default(), here,
    )).id();
    let (player, peer) = game.join(1, here);
    let (stranger, away) = game.join(2, data::entrance());
    for entity in [player, stranger] {
        game.0.world_mut().entity_mut(entity).insert(Target::new(stone));
        game.0.world_mut().write_message(PlayerInputEvent::new(entity, MorphRequest));
    }
    game.0.update();
    let forms = |game: &mut Game| {
        let updates = game.0.world_mut().resource_mut::<SynchronizationCollector>().collect_updates();
        updates.iter().filter(|update| format!("{update:?}").contains("FormTaken")).count()
    };
    // The form skills need no learning, and nothing else is granted.
    let status = game.0.world().get::<ActiveStatusEffects>(player).unwrap();
    assert!(disguise::form_grants(status, skill("SKILL_MUHAN_SOLO_A_75_ATTACK02")));
    assert!(!disguise::form_grants(status, skill("SKILL_MUHAN_SOLO_B_75_ATTACK02")));
    assert_eq!(forms(&mut game), 1, "somebody in another place gets nothing");
    // Another yes while the form lasts changes nothing.
    game.0.world_mut().write_message(PlayerInputEvent::new(player, MorphRequest));
    game.0.update();
    assert_eq!((forms(&mut game), received::<FormEnded>(&peer).len()), (0, 0));
    // Home again: the look and the skill bar go back, once.
    game.0.world_mut().entity_mut(player).insert(data::entrance());
    for _ in 0..3 {
        game.0.update();
    }
    assert!(!disguise::is_monster(game.0.world().get::<ActiveStatusEffects>(player).unwrap()));
    assert_eq!((received::<FormEnded>(&peer).len(), received::<FormEnded>(&away).len()), (1, 0));
}
