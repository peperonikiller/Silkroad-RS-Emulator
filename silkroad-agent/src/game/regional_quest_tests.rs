use super::*;
use std::collections::BTreeSet;

fn rule(id: u32) -> &'static HuntDefinition {
    HUNTS.iter().find(|q| q.id == id).unwrap()
}

#[test]
fn all_regional_records_have_consistent_objective_and_reward_shapes() {
    let mut ids = BTreeSet::new();
    let mut codes = BTreeSet::new();
    let mut quest_items = BTreeSet::new();
    let (mut hunts, mut collects, mut packages, mut visits, mut prerequisites) = (0, 0, 0, 0, 0);
    for quest in HUNTS {
        if !quest.previous.is_empty() {
            prerequisites += 1;
        }
        for &id in quest.previous {
            assert!(ids.contains(&id), "{} must follow {id}", quest.code);
            let prerequisite = rule(id);
            assert!(quest.race == prerequisite.race || quest.id == 222);
        }
        assert!(ids.insert(quest.id) && codes.insert(quest.code));
        assert!(quest.giver > 0 && quest.turn_in > 0 && quest.ready_line > quest.turn_in_line);
        assert!((1..=2).contains(&quest.monsters.len()));
        assert!(quest.monsters.iter().all(|&(_, count)| count > 0));
        if let Some((item, count)) = quest.item_reward {
            assert!((38989..=38991).contains(&item) && count > 0 && quest.sp == 0);
        } else {
            assert!(quest.sp > 0 || expansion_slots(quest.id).is_some());
        }
        if quest.delivery() {
            assert_eq!(quest.monsters, &[(0, 1)]);
            assert!(quest.collection.is_none());
            if quest.packages.is_empty() {
                visits += 1;
            } else {
                packages += 1;
                assert!(quest.packages.iter().all(|&item| quest_items.insert(item)));
            }
        } else {
            assert!(quest.packages.is_empty());
            assert!(quest.monsters.iter().all(|&(monster, _)| monster > 0));
            if let Some(collection) = &quest.collection {
                collects += 1;
                assert_eq!(collection.items.len(), quest.monsters.len());
                assert!(collection.items.iter().all(|&item| quest_items.insert(item)));
                assert!(!collection.sources.is_empty());
                assert!(
                    collection
                        .sources
                        .iter()
                        .all(|&(id, chance)| id > 0 && (1..=100).contains(&chance))
                );
                assert!(collection.items.len() == 1 || collection.items.len() == collection.sources.len());
            } else {
                hunts += 1;
            }
        }
    }
    assert_eq!(
        (hunts, collects, packages, visits, prerequisites),
        (66, 112, 102, 24, 108)
    );
}

#[test]
fn both_origins_and_completed_prerequisites_are_enforced_after_restore() {
    assert!(rule(1128).allowed(Race::Chinese));
    assert!(!rule(1128).allowed(Race::European));
    assert!(rule(1249).allowed(Race::European));
    assert!(!rule(1249).allowed(Race::Chinese));
    assert!(rule(1223).allowed(Race::Chinese));
    assert!(rule(1223).allowed(Race::European));
    let mut journal = QuestJournal::default();
    assert!(rule(1245).unlocked(&journal));
    assert!(!rule(1249).unlocked(&journal));
    for state in [QuestState::Hunting, QuestState::Ready, QuestState::Completed] {
        journal.quests.insert(
            1245,
            StoredQuest { reward_pending: false, objective_counts: vec![2], ..StoredQuest::new(1245, state) },
        );
        assert_eq!(rule(1249).unlocked(&journal), state == QuestState::Completed);
    }
}

#[test]
fn regional_tokens_packages_and_multi_source_drops_use_the_correct_references() {
    assert_eq!(rule(1165).packages, &[40108, 40109]);
    assert_eq!(
        rule(1245).collection.as_ref().unwrap().sources,
        &[(5850, 50), (5851, 50)]
    );
    assert_eq!(rule(1245).item_reward, Some((38989, 5)));
    assert_eq!(rule(1373).turn_in, 2061);
    assert_eq!(rule(1373).item_reward, Some((38990, 4)));
    assert_eq!(rule(1223).item_reward, Some((38991, 10)));
    assert_eq!(rule(1179).monsters, &[(1963, 320)]);
    assert_eq!((rule(1179).exp, rule(1179).sp), (267398, 343));
}

#[test]
fn bag_entitlements_recover_once_before_loading_the_last_slot() {
    let row = |id, state| StoredQuest { reward_pending: true, objective_counts: vec![], ..StoredQuest::new(id, state) };
    for (first, second) in [(220, 221), (252, 253)] {
        let mut journal = vec![row(first, QuestState::Ready)];
        assert_eq!(inventory_size(&journal), 49);
        journal[0].state = QuestState::Completed;
        journal.push(row(second, QuestState::Hunting));
        assert_eq!(inventory_size(&journal), 59);
        journal[1].state = QuestState::Completed;
        journal.push(row(1128, QuestState::Completed));
        journal.push(row(first, QuestState::Completed));
        assert_eq!(inventory_size(&journal), 63);
        let mut inventory = Inventory::new(49);
        assert_eq!(inventory.expand_bag(expansion_slots(first).unwrap()), Some(59));
        assert_eq!(inventory.expand_bag(expansion_slots(second).unwrap()), Some(63));
        assert!(inventory.slot_from_raw(62).is_ok());
        assert!(inventory.slot_from_raw(63).is_err());
        assert_eq!(inventory.expand_bag(usize::MAX), None);
        assert_eq!(inventory.expand_bag(192), None);
        assert_eq!(inventory.size(), 63);
    }
}

#[test]
fn both_expansion_routes_converge_and_use_the_turn_in_level() {
    for (first, second) in [(220, 221), (252, 253)] {
        let mut journal = QuestJournal::default();
        for (id, size) in [(first, 59), (second, 63), (222, 67), (223, 71)] {
            assert!(rule(id).unlocked(&journal));
            if id != 223 {
                assert!(!rule(223).unlocked(&journal));
            }
            journal.quests.insert(
                id,
                StoredQuest { reward_pending: false, objective_counts: vec![], ..StoredQuest::new(id, QuestState::Completed) },
            );
            assert_eq!(
                inventory_size(&journal.quests.values().cloned().collect::<Vec<_>>()),
                size
            );
        }
    }
    assert_eq!(
        TurnInFee::for_quest(222, 70, QuestTransition::Complete),
        TurnInFee::GeneralTokens
    );
    assert_eq!(
        TurnInFee::for_quest(222, 71, QuestTransition::Complete),
        TurnInFee::Gold(10_000)
    );
    assert_eq!(TurnInFee::for_quest(222, 71, QuestTransition::Abandon), TurnInFee::Free);
    assert_eq!(
        TurnInFee::for_quest(223, 90, QuestTransition::Complete),
        TurnInFee::Free
    );
}

#[test]
#[ignore = "uses local 1.696 archives and server config, run from emulator root"]
fn packed_quest_routes() {
    // Cargo runs binary tests from silkroad-agent. Run this one from the
    // actual server root so WorldPlugin also loads cluster/region_bind_assoc.
    // Avoid changing the working directory of any parallel tests.
    if !std::path::Path::new("configs/agent_server.toml").is_file() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        assert!(root.join("configs/agent_server.toml").is_file());
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .current_dir(root)
            .args(["--ignored", "packed_quest_routes", "--nocapture"])
            .status().unwrap();
        assert!(result.success());
        return;
    }
    let mut app = App::new();
    let game = crate::config::get_config().game.clone();
    let cap = game.max_level;
    app.insert_resource(game);
    app.add_plugins(crate::world::WorldPlugin);
    let rules = app.world().resource::<StarterQuests>();
    let mut reached = std::collections::BTreeSet::new();
    for def in all_rules() {
        let Some(q) = rules.by_id(def.id) else {
            println!("MISSING {} {}", def.id, def.code);
            continue;
        };
        if !q.can_offer_up_to(cap) {
            println!("ROUTE {} {} giver={} receiver={} targets={} level={}", def.id, def.code,
                q.offer_marker.is_some(), !q.turn_in_markers.is_empty(),
                q.objectives.iter().all(|o| o.marker.is_some()), q.data.level);
        } else if !def.previous.is_empty() && !def.previous.iter().any(|id| reached.contains(id)) {
            println!("REQUIRES {} {} {:?}", def.id, def.code, def.previous);
        } else {
            reached.insert(def.id);
        }
    }
    println!("REACHABLE {} total, {} supplier", reached.len(), reached.iter().filter(|&&id| supplier::offer(id).is_some()).count());
    assert_eq!(reached.len(), rules.available_count(cap));
    assert_eq!(EGYPT.len(),116);
    assert_eq!(rules.by_id(424).unwrap().gold_reward(),2340);
    assert_eq!(rules.by_id(425).unwrap().definition.previous,&[424]);
    assert_eq!(rules.by_id(426).unwrap().objectives.len(),2);
    assert_eq!(rules.by_id(438).unwrap().definition.packages.len(),2);
    assert!((1052..=1115).all(|id| rules.by_id(id).is_some()));
}

#[test]
fn a_kill_credits_every_objective_that_names_the_monster() {
    let find = |id| HUNTS.iter().chain(EGYPT).find(|q| q.id == id).unwrap();
    // Both items of quest 512 come from the same monster.
    assert_eq!(find(512).credited_by(32809), [(0, 100), (1, 100)]);
    // One item from several monsters is a single objective.
    assert_eq!(find(1245).credited_by(5850), [(0, 50)]);
    assert_eq!(find(1245).credited_by(5851), [(0, 50)]);
    assert!(find(512).credited_by(32801).is_empty());
    for quest in HUNTS.iter().chain(EGYPT).filter(|q| !q.delivery()) {
        let monsters: BTreeSet<_> = match &quest.collection {
            Some(collection) => collection.sources.iter().map(|s| s.0).collect(),
            None => quest.monsters.iter().map(|m| m.0).collect(),
        };
        let credited: BTreeSet<_> = monsters.iter().flat_map(|&id| quest.credited_by(id)).map(|c| c.0).collect();
        assert_eq!(credited, (0..quest.monsters.len()).collect(), "{} cannot be completed", quest.code);
    }
}

#[test]
fn a_reward_settled_at_login_awards_the_same_points_as_a_live_level_up() {
    let mut loaded = loaded_character();
    award_level_ups(&mut loaded, 0);
    assert_eq!((loaded.strength, loaded.intelligence, loaded.stat_points), (25, 30, 4));
    let mut live = StatPoints::new(Stats::new_preallocated(25, 30), 4);
    award_level_ups(&mut loaded, 2);
    live.apply_level_up();
    live.apply_level_up();
    assert_eq!(
        (loaded.strength, loaded.intelligence, loaded.stat_points),
        (live.stats().strength(), live.stats().intelligence(), live.remaining_points())
    );
    assert_eq!((loaded.strength, loaded.intelligence, loaded.stat_points), (27, 32, 10));
}

fn loaded_character() -> WorldJoinCharacter {
    WorldJoinCharacter {
        academy_xp: 0,
        id: 11,
        name: "Fixture".into(),
        race: silkroad_agent_persistence::CharacterRace::Chinese,
        reference_id: 1907,
        scale: 0,
        level: 6,
        max_level: 6,
        experience: 0,
        skill_points: 0,
        skill_experience: 0,
        strength: 25,
        intelligence: 30,
        stat_points: 4,
        current_hp: 100,
        current_mp: 100,
        berserk_points: 0,
        berserk_level: 0,
        gold: 0,
        beginner_mark: false,
        game_master: false,
        return_teleport_id: None,
        reverse_points: [None; 5],
        location: silkroad_agent_persistence::SavedLocation { region: 0, x: 0., y: 0., z: 0., heading: 0 },
        items: vec![],
        masteries: vec![],
        skills: vec![],
        hotbar: vec![],
        quests: vec![],
        account_quests: vec![],
        collections: vec![],
        mall_bag_expanded: false,
        macro_settings: vec![],
        guide_flags: 0,
    }
}

/// Jupiter: 127 quests of the field and the temple, and two for goods of monsters from level 111 on.
/// Arabia: 82 quests from level 121 on. The Sky Temple: 26, all from level 131 on.
#[test]
#[ignore = "requires configured Media.pk2 and Data.pk2"]
fn packed_quests_of_the_late_areas() {
    // The server root, for the same reason as above.
    if !std::path::Path::new("configs/agent_server.toml").is_file() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut runs: Vec<_> = [110, 120, 128, 140].map(|cap: u8| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .current_dir(root)
                .env("LATE_AREAS_CAP", cap.to_string())
                .args(["--ignored", "packed_quests_of_the_late_areas", "--nocapture"])
                .spawn().unwrap()
        }).into();
        assert!(runs.iter_mut().all(|run| run.wait().unwrap().success()));
        return;
    }
    let cap: u8 = std::env::var("LATE_AREAS_CAP").map_or(140, |cap| cap.parse().unwrap());
    let mut app = App::new();
    let mut game = crate::config::get_config().game.clone();
    game.max_level = cap;
    app.insert_resource(game);
    app.add_plugins(crate::world::WorldPlugin);
    let rules = app.world().resource::<StarterQuests>();
    let jupiter: Vec<u32> = (915..=1041).chain([826, 876]).collect();
    let arabia: Vec<u32> = (1448..=1516).chain(1752..=1764).collect();
    let ice = vec![1780, 1781, 1782, 1783, 1784, 1785, 1798, 1800];
    let fire: Vec<u32> = (1786..=1805).filter(|id| !ice.contains(id)).collect();
    assert_eq!((jupiter.len(), arabia.len(), ice.len() + fire.len()), (129, 82, 26));
    for (ids, lowest) in [(jupiter, 111), (arabia, 121), (ice, 125), (fire, 131)] {
        let wrong: Vec<u32> = ids.into_iter()
            .filter(|&id| rules.by_id(id).is_none_or(|rule| rule.can_offer(cap) != (cap >= rule.data.level.max(lowest)))).collect();
        assert!(wrong.is_empty(), "with the highest level {cap}: {wrong:?}");
    }
    // The deliveries of hunters and thieves at level 115.
    for (id, giver, receiver) in [(854, 35152, 35151), (904, 35157, 35156)] {
        let rule = rules.by_id(id).unwrap();
        assert_eq!((rule.definition.giver, rule.definition.turn_in, rule.can_offer(cap)), (giver, receiver, cap >= 115));
        assert!(!rule.can_offer(114));
    }
    // A lamp quest is there for its span of levels, as soon as the area of its monster is open.
    let mut lamps = 0;
    for &id in more::LAMP_IDS {
        let range = more::lamp_range(id).unwrap();
        let rule = rules.by_id(id).unwrap();
        let open = (*range.start()..=cap.min(*range.end())).filter(|&level| rule.can_offer(level)).count();
        assert_eq!(open, range.filter(|&level| level <= cap).count(), "lamp {id} with the highest level {cap}");
        lamps += usize::from(rule.can_offer_up_to(cap));
    }
    assert_eq!(lamps, match cap { 110 => 20, 120 => 25, 128 | 140 => 35, _ => unreachable!() });
    if cap == 140 {
        assert_eq!(rules.available_count(cap), 1245);
    }
}
