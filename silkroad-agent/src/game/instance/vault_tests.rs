//! The fights that quests lead a whole party to, with the clock in the hands of the test.
use super::super::trial::EnterTrial;
use super::super::vault::{FoeFell, Ground, VAULTS};
use super::*;
use crate::comp::EntityReference;
use crate::event::EntityDeath;
use crate::game::quest::QuestJournal;
use silkroad_agent_persistence::{QuestState, StoredQuest};
use silkroad_protocol::quest::{QuestDialogue, QuestNotice};

const QUESTS: [u32; 5] = [141, 276, 287, 294, 311];

fn row(quest: u32, state: QuestState) -> QuestJournal {
    QuestJournal::for_test(StoredQuest::new(quest, state))
}

impl Game {
    fn with_vaults() -> Self {
        let mut game = Self::new();
        let grounds = VAULTS.iter().filter_map(|arena| {
            let vault = arena.vault.as_ref()?;
            Some((vault.quest, Arc::new(Ground::flat(vault))))
        });
        game.app.world_mut().resource_mut::<Instances>().vaults = Some(grounds.collect());
        game
    }

    fn hunter(&mut self, id: u32, quest: u32, state: QuestState) -> (Entity, DetachedPeer) {
        let (player, peer) = self.join(id, 100);
        self.change(player, |player| {
            player.insert(row(quest, state));
        });
        (player, peer)
    }

    fn lead(&mut self, player: Entity, quest: u32) {
        self.app.world_mut().write_message(EnterTrial { player, quest });
        self.app.update();
    }

    /// The ordered foes appear.
    fn called(&mut self) -> Vec<(u32, Entity)> {
        let orders: Vec<_> = self.app.world_mut().resource_mut::<Messages<SpawnMonster>>().drain().collect();
        orders.into_iter().map(|order| {
            let rarity = silkroad_definitions::rarity::EntityRarityType::Normal.into();
            let body = GameEntity { unique_id: 7000, ref_id: order.ref_id };
            let foe = (Monster { target: None, rarity }, body, order.beside.unwrap(), Health::new(10), GoalTracker::default());
            (order.ref_id, self.app.world_mut().spawn(foe).id())
        }).collect()
    }

    fn slay(&mut self, foe: Entity) {
        let body = *self.app.world().get::<GameEntity>(foe).unwrap();
        self.app.world_mut().get_mut::<Health>(foe).unwrap().reduce(10);
        self.app.world_mut().write_message(EntityDeath { died: EntityReference(foe, body), killer: None });
        self.app.update();
    }

    fn fallen(&mut self) -> Vec<(Entity, u8)> {
        let all = self.app.world_mut().resource_mut::<Messages<FoeFell>>().drain().collect::<Vec<_>>();
        all.into_iter().map(|fell| (fell.player, fell.number)).collect()
    }
}

fn notices(peer: &DetachedPeer) -> Vec<String> {
    sent::<QuestNotice>(peer).into_iter().map(|notice| notice.text_key).collect()
}

#[test]
fn a_party_fights_one_foe_after_the_other() {
    let foes: [&[u32]; 5] = [&[5951], &[22640, 22641, 22642, 22643], &[22644, 22645, 22646, 22647], &[22648, 22649, 22651, 22650], &[22653, 22652, 22654]];
    for (quest, foes) in QUESTS.into_iter().zip(foes) {
        let mut game = Game::with_vaults();
        let (a, peer) = game.hunter(1, quest, QuestState::Hunting);
        let (b, _b) = game.hunter(2, quest, QuestState::Completed);
        // No quest, too far away, and somebody who is not in the party.
        let (c, _c) = game.join(3, 100);
        let (d, _d) = game.hunter(4, quest, QuestState::Hunting);
        let (e, _e) = game.hunter(5, quest, QuestState::Hunting);
        let mut far = town();
        far = far.beside(silkroad_game_base::GlobalPosition(far.position().0 + cgmath::Vector3::new(800., 0., 0.)), Heading(0.));
        game.change(d, |d| { d.insert(far); });
        game.party(&[a, b, c, d]);
        game.lead(a, quest);
        assert!(game.arrive(a) && game.arrive(b), "{quest}");
        assert!(!game.arrive(c) && !game.arrive(d) && !game.arrive(e), "{quest}");
        let copy = game.copy(a);
        assert!(copy != 0 && game.copy(b) == copy);
        game.step(1);
        // Dead players still count.
        game.change(b, |b| { b.get_mut::<Health>().unwrap().reduce(100); });
        for (n, &foe) in foes.iter().enumerate() {
            game.step(3);
            let here = game.called();
            assert_eq!(here.iter().map(|foe| foe.0).collect::<Vec<_>>(), [foe], "{quest}");
            game.step(1);
            assert_eq!(game.app.world().get::<GoalTracker>(here[0].1).unwrap().attack_target(), Some(a));
            game.slay(here[0].1);
            let mut fell = game.fallen();
            fell.sort();
            let mut both = [(a, n as u8), (b, n as u8)];
            both.sort();
            assert_eq!(fell, both, "{quest}");
        }
        assert!(notices(&peer).len() == 1 + 2 * foes.len(), "it begins, and each foe comes and falls");
        game.step(59);
        assert!(!game.arrive(a), "there is time for the loot");
        game.step(1);
        assert!(game.arrive(a) && game.arrive(b));
        assert_eq!((game.copy(a), game.region(a), game.copy(b)), (0, 25000, 0));
        for _ in 0..2 {
            game.step(1);
        }
        assert_eq!(game.open_copies(), 0);
    }
}

#[test]
fn only_the_leader_of_a_sharing_party_opens_the_way() {
    let mut game = Game::with_vaults();
    let (a, peer) = game.hunter(1, 294, QuestState::Hunting);
    let (b, other) = game.hunter(2, 294, QuestState::Hunting);
    let said = |peer: &DetachedPeer| sent::<QuestDialogue>(peer).into_iter().map(|page| page.text_key).collect::<Vec<_>>();
    game.lead(a, 294);
    assert_eq!(said(&peer), ["SN_TALK_QNO_TQ_GENERALORDER_4_26"], "no party");
    game.app.insert_resource(Parties::for_test(&[a, b], 1));
    game.lead(a, 294);
    assert_eq!(said(&peer), ["SN_TALK_QNO_TQ_GENERALORDER_4_26"], "it does not share");
    game.party(&[a, b]);
    game.lead(b, 294);
    assert_eq!(said(&other), ["SN_TALK_QNO_TQ_GENERALORDER_4_30"]);
    // After the use of an item it is a notice.
    game.change(b, |b| { b.insert(row(276, QuestState::Hunting)); });
    game.lead(b, 276);
    assert_eq!(notices(&other), ["SN_TALK_QNO_TQ_STONEBOARD_4_24"]);
    // A leader who has finished the quest cannot open it.
    game.change(a, |a| { a.insert(row(294, QuestState::Completed)); });
    game.lead(a, 294);
    assert_eq!(sent::<GateTravelResult>(&peer).len(), 1);
    assert_eq!(game.open_copies(), 0);
    // One fight at a time, also when two requests come at once.
    game.change(a, |a| { a.insert(row(294, QuestState::Hunting)); });
    for _ in 0..2 {
        game.app.world_mut().write_message(EnterTrial { player: a, quest: 294 });
    }
    game.app.update();
    assert_eq!(game.open_copies(), 1);
}

#[test]
fn the_time_runs_out_with_two_warnings() {
    let mut game = Game::with_vaults();
    let (a, peer) = game.hunter(1, 141, QuestState::Hunting);
    let (b, _b) = game.hunter(2, 141, QuestState::Hunting);
    game.party(&[a, b]);
    game.lead(a, 141);
    assert!(game.arrive(a));
    // The other one never leaves the loading screen.
    game.step(1);
    assert!(notices(&peer).is_empty());
    game.step(30);
    game.step(1);
    let foe = game.called()[0].1;
    notices(&peer);
    let mut heard = vec![];
    for _ in 0..21 {
        game.step(60);
        heard.extend(notices(&peer));
    }
    let line = |n: u8| format!("SN_TALK_QNO_RM_OLDWOMAN_6_{n:02}");
    assert_eq!(heard, [line(30), line(31), line(17)]);
    assert!(game.app.world().get_entity(foe).is_err() && game.fallen().is_empty());
    game.step(15);
    assert!(game.arrive(a) && game.copy(a) == 0);
}

#[test]
fn a_fight_that_everybody_left_is_over() {
    let mut game = Game::with_vaults();
    let (a, _a) = game.hunter(1, 276, QuestState::Hunting);
    let (b, _b) = game.hunter(2, 276, QuestState::Hunting);
    game.party(&[a, b]);
    game.lead(a, 276);
    assert!(game.arrive(a) && game.arrive(b));
    game.step(1);
    game.step(1);
    let first = game.called()[0].1;
    // One is disconnected, the other one goes on.
    game.app.world_mut().despawn(b);
    game.step(1);
    assert_eq!(game.open_copies(), 1);
    game.slay(first);
    assert_eq!(game.fallen(), [(a, 0)]);
    game.change(a, |a| { a.insert(town()); });
    game.step(1);
    game.step(1);
    assert_eq!(game.open_copies(), 0);
    // And the way is free for the next try, from the first foe on.
    let (b, _b) = game.hunter(3, 276, QuestState::Hunting);
    game.party(&[a, b]);
    game.lead(a, 276);
    assert!(game.arrive(a) && game.arrive(b));
    game.step(1);
    game.step(1);
    assert_eq!(game.called()[0].0, 22640);
}

/// The maps, the monsters and the words are really in the client.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_quest_fights_of_the_client_data() {
    use crate::world::WorldData;
    let open = |name| {
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), crate::world::BLOWFISH_KEY).unwrap()
    };
    WorldData::load_data_from(&open("SILKROAD_MEDIA_PK2")).unwrap();
    let regions: Vec<_> = VAULTS.iter().map(|arena| arena.entrance().position().region().id()).collect();
    let wanted = |region: silkroad_definitions::Region| regions.contains(&region.id());
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), wanted).unwrap();
    let mesh = Navmesh::from(mesh);
    for arena in &VAULTS {
        let vault = arena.vault.as_ref().unwrap();
        let ground = Ground::read(vault, &mesh);
        let ground = ground.unwrap_or_else(|reason| panic!("{}: {reason}", arena.name));
        let marker = arena.entrance().location();
        println!("{}: middle {:?}, arrival {:?}", arena.name, ground.middle.to_local().1, ground.arrival.position().to_local().1);
        assert!(cgmath::MetricSpace::distance(ground.middle.0, marker.0) < 500., "{}", arena.name);
        for id in vault.monsters() {
            let monster = WorldData::characters().find_id(id).unwrap();
            assert!(monster.common.service && monster.common.id.starts_with("MOB_QT_"), "{}", monster.common.id);
        }
        assert_eq!(WorldData::quests().find_id(vault.quest).unwrap().level, arena.levels.0);
        assert!(!vault.keys().is_empty());
    }
}
