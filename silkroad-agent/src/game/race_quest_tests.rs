//! Every quest with the real client data, played by each race that may have it, at the lowest level
//! that may take it. All faults are collected first. The table at the end names every one.
use super::*;
use crate::game::alchemy::stones::catalog::table;
use crate::game::equipment::{plan_move, Wearer};
use crate::comp::mastery::MasteryKnowledge;
use silkroad_data::common::RefOrigin;
use std::collections::HashMap;
use std::fs::File;
use std::panic::{catch_unwind, AssertUnwindSafe};

type Media = pk2_sync::sync::readonly::Pk2<File>;

fn open(name: &str) -> Media {
    pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap()
}

fn rows(media: &Media, file: &str) -> Vec<Vec<String>> {
    let text = table(media, file).unwrap();
    // A row ends with CR LF. A text can have a plain LF inside.
    text.split("\r\n").map(|line| line.split('\t').map(String::from).collect()).collect()
}

/// What the client's own tables say, read apart from the generated rules.
struct Published {
    /// 0 for Chinese, 1 for European, 3 for both.
    races: HashMap<String, String>,
    /// Item codes and amounts.
    items: HashMap<u32, Vec<(String, u64)>>,
    texts: HashMap<String, String>,
}

impl Published {
    fn read(media: &Media) -> Self {
        let mut items: HashMap<u32, Vec<_>> = HashMap::new();
        for row in rows(media, "RefQuestRewardItems.txt").iter().filter(|row| row.len() > 7) {
            let Ok(id) = row[0].trim_start_matches('\u{feff}').parse() else { continue };
            items.entry(id).or_default().push((row[3].clone(), row[7].parse().unwrap()));
        }
        let texts = rows(media, "textquest_otherstring.txt").iter().filter(|row| row[0].ends_with(".txt"))
            .flat_map(|file| rows(media, &file[0]))
            .filter(|row| row.len() > 9).map(|row| (row[2].clone(), row[9].clone())).collect();
        let races = rows(media, "QuestContentsData.txt").into_iter().filter(|row| row.len() > 2)
            .map(|row| (row[0].trim_start_matches('\u{feff}').to_owned(), row[2].clone())).collect();
        Self { races, items, texts }
    }

    /// EXP and SP of the reward text, for quests without a row in the reward table.
    fn text_reward(&self, key: &str) -> Option<(u64, u32)> {
        let text = self.texts.get(key)?;
        let mut plain = String::new();
        let mut tag = false;
        for letter in text.chars() {
            match letter {
                '<' => { tag = true; plain.push(' '); },
                '>' => tag = false,
                _ if !tag => plain.push(letter),
                _ => {},
            }
        }
        let after = |word: &str| -> u64 {
            let Some((_, rest)) = plain.split_once("Reward").and_then(|(_, reward)| reward.split_once(word)) else { return 0 };
            rest.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == ',').filter(|c| *c != ',')
                .collect::<String>().parse().unwrap_or(0)
        };
        // The later quests of Arabia say "Experience" and "Skill Exp". In Korean both kinds use the same words.
        plain.contains("Reward").then(|| (after("EXP ").max(after("Experience ")), after("Skill Points ").max(after("Skill Exp ")) as u32))
    }
}

/// The lamp quests belong to a season and a level range. `more_quest_tests` checks them.
fn audited(id: u32) -> bool {
    more::lamp_range(id).is_none()
}

fn race_origin(race: Race) -> RefOrigin {
    if race == Race::Chinese { RefOrigin::Chinese } else { RefOrigin::European }
}

fn label(race: Race) -> &'static str {
    if race == Race::Chinese { "Chinese" } else { "European" }
}

fn masteries(race: Race) -> std::ops::RangeInclusive<u32> {
    if race == Race::Chinese { 257..=276 } else { 513..=518 }
}

/// Everything earned since level 1.
fn total_exp(level: u8, exp: u64) -> u64 {
    (1..level).map(|level| WorldData::levels().get_exp_for_level(level).unwrap()).sum::<u64>() + exp
}

fn names(game: &Game, id: u32) -> bool {
    game.player::<QuestSession, _>(|session| match session.dialogue.as_ref().map(|dialogue| &dialogue.page) {
        Some(DialoguePage::SelectQuest { ids, .. }) => ids.contains(&id),
        Some(DialoguePage::Gift { quest, .. } | DialoguePage::Select { quest, .. } | DialoguePage::Confirm { quest, .. }
            | DialoguePage::Steps { quest, .. } | DialoguePage::Mode { quest }) => *quest == id,
        _ => false,
    })
}

fn givers(rule: &StarterQuest) -> Vec<u32> {
    match (supplier::offer(rule.id()), rule.more) {
        (Some(offer), _) => offer.vendors.to_vec(),
        (_, Some(more)) => more.givers.to_vec(),
        _ => vec![rule.definition.giver],
    }
}

struct Audit {
    game: Game,
    published: Published,
    faults: Vec<String>,
    checks: BTreeMap<&'static str, usize>,
}

impl Audit {
    fn fault(&mut self, race: Race, id: u32, what: impl std::fmt::Display) {
        let code = self.game.rule(id).data.code.clone();
        self.faults.push(format!("{}\t{id}\t{code}\t{what}", label(race)));
    }

    /// Runs a part of the play and notes the first thing that is not as expected.
    fn part(&mut self, name: &'static str, race: Race, id: u32, run: impl FnOnce(&mut Self) -> Result<(), String>) {
        *self.checks.entry(name).or_default() += 1;
        match catch_unwind(AssertUnwindSafe(|| run(self))) {
            Ok(Ok(())) => {},
            Ok(Err(what)) => self.fault(race, id, format!("{name}: {what}")),
            Err(panic) => {
                let what = panic.downcast_ref::<String>().cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|text| text.to_string())).unwrap_or_default();
                self.fault(race, id, format!("{name}: {what}"));
            },
        }
    }

    fn enter_with_previous(&mut self, id: u32, race: Race, level: u8, previous: Option<u32>) {
        self.game.level = level;
        self.game.join(id, race);
        if let Some(previous) = previous {
            self.game.stored.rows.insert(previous, StoredQuest::new(previous, QuestState::Completed));
        }
        // The second bag expansion costs two General's Tokens up to level 70.
        if id == 222 && level <= 70 {
            self.game.stored.bag.insert(17, (38991, 2));
        }
        self.game.relog();
        self.game.equip(id);
    }

    /// Neither on the list of a giver nor by a request that names it.
    fn refused(&mut self, id: u32) -> Result<(), String> {
        let rule = self.game.rule(id);
        for npc in givers(rule) {
            self.game.talk(npc);
            if names(&self.game, id) {
                return Err(format!("{npc} offers it"));
            }
            self.game.send(AcceptQuest { quest: id });
            if self.game.open_writes() > 0 || self.game.state(id).is_some() {
                return Err(format!("{npc}: a direct request is accepted"));
            }
        }
        Ok(())
    }

    fn refusals(&mut self, id: u32, race: Race) {
        let (definition, level) = (self.game.rule(id).definition, self.game.rule(id).data.level.max(1));
        let previous = definition.previous.first().copied();
        if !definition.allowed(race) {
            self.part("refused for the other race", race, id, |audit| {
                audit.enter_with_previous(id, race, cap(id), previous);
                audit.refused(id)
            });
            return;
        }
        if level > 1 {
            self.part("refused below the level", race, id, |audit| {
                audit.enter_with_previous(id, race, level - 1, previous);
                audit.refused(id)
            });
        }
        if previous.is_some() {
            self.part("refused before the earlier quest", race, id, |audit| {
                audit.enter_with_previous(id, race, cap(id), None);
                // A supplier's gift has no way to a quest before it.
                if supplier::offer(id).is_some() { Ok(()) } else { audit.refused(id) }
            });
        }
        if self.game.rule(id).more.is_some_and(|more| more.job.is_some()) {
            self.part("refused without the job", race, id, |audit| {
                audit.enter_with_previous(id, race, cap(id), previous);
                audit.game.relog();
                audit.refused(id)
            });
        }
    }

    /// The data of the client against the rule.
    fn data(&mut self, id: u32, race: Race) {
        self.part("data", race, id, |audit| {
            let rule = audit.game.rule(id);
            let (definition, code) = (rule.definition, rule.data.code.as_str());
            let mut wrong = Vec::new();
            let expected = match audit.published.races.get(code).map(String::as_str) {
                Some("0") => Some(Race::Chinese),
                Some("1") => Some(Race::European),
                _ => None,
            };
            // Its texts have speeches for both. See docs/npc-quests.md.
            let expected = expected.filter(|_| id != 29);
            if expected != definition.race {
                wrong.push(format!("race {}, client {}", definition.race.map_or("both", label), expected.map_or("both", label)));
            }
            let sp_exp = rule.more.map_or(0, |more| more.sp_exp);
            let paid = (definition.exp, rule.skill_points(), sp_exp, rule.gold_reward());
            let row = rule.data.reward.as_ref().map(|row| (row.exp, row.sp, row.sp_exp, row.gold));
            let text = audit.published.text_reward(&format!("SN_PAYCON_{}",
                // The towns share the text of a daily quest.
                if code.starts_with("QSP_DAILY_") { &code[..12] } else { code }));
            let agrees = supplier::offer(id).is_some() || row == Some(paid)
                || row.is_none_or(|row| row == (0, 0, 0, 0) || row.1 != paid.1) && text.is_some_and(|text| text == (paid.0, paid.1))
                || row.is_none() && paid == (0, 0, 0, 0);
            if let Some((1805, (_, points))) = text.map(|reward| (id, reward)) {
                let expected = if points == 15_400 { 960_000 } else { 430_000 };
                if paid.3 != expected {
                    wrong.push(format!("Bound Souls paid {} gold, expected {expected}", paid.3));
                }
            }
            if !agrees {
                wrong.push(format!("pays {paid:?}, table {row:?}, text {text:?}"));
            }
            let code_of = |id: u32| WorldData::items().find_id(id).unwrap().common.id.to_string();
            let mut gifts: Vec<_> = definition.item_reward.iter().chain(rule.more.iter().flat_map(|more| more.gifts())).map(|&(id, n)| (code_of(id), u64::from(n)))
                .chain(rule.more.iter().flat_map(|more| more.select).map(|&(id, _)| (code_of(id), 1))).collect();
            let mut listed = audit.published.items.get(&id).cloned().unwrap_or_default();
            // A row without an item is the job experience of one collected item, or a step of the skill points.
            let pay: Vec<u64> = listed.extract_if(.., |(code, _)| code == "xxx").map(|(_, n)| n).collect();
            let part: Vec<u64> = rule.more.and_then(|more| more.job.as_ref()).and_then(|job| job.part).map(|part| part.1).into_iter()
                .chain(pages::pay_steps(id).iter().map(|step| step.1.into())).collect();
            if pay != part {
                wrong.push(format!("job experience {part:?}, client {pay:?}"));
            }
            gifts.sort();
            listed.sort();
            if supplier::offer(id).is_none() && gifts != listed {
                wrong.push(format!("gives {gifts:?}, client {listed:?}"));
            }
            if wrong.is_empty() { Ok(()) } else { Err(wrong.join("; ")) }
        });
    }

    fn play(&mut self, id: u32, race: Race, woman: bool, safe_mode: bool) {
        let rule = self.game.rule(id);
        let (definition, more, level) = (rule.definition, rule.more, rule.data.level.max(1));
        self.game.woman = woman;
        self.part("played", race, id, |audit| {
            audit.enter_with_previous(id, race, level, definition.previous.last().copied());
            let game = &mut audit.game;
            for npc in givers(game.rule(id)) {
                if game.rule(id).more.is_some_and(|more| more.party_line().is_some()) {
                    break;
                }
                game.talk_about(npc, id);
                let asks = game.page().is_some_and(|page| page == format!("Question {{ quest: {id} }}"));
                if game.offered() != Some(QuestTransition::Accept) && !asks {
                    return Err(format!("{npc} does not offer it: {:?}", game.page()));
                }
            }
            game.accept(id, safe_mode);
            game.relog();
            game.equip(id);
            if !game.rule(id).delivery() {
                for (index, objective) in game.rule(id).objectives.iter().enumerate() {
                    let sources: Vec<u32> = match &definition.collection {
                        // The second objective is the wait, which takes the place of the feathers.
                        Some(_) if index == 1 && pages::one_is_enough(id) => vec![],
                        Some(all) if all.items.len() == 1 => all.sources.iter().map(|source| source.0).collect(),
                        // What is behind the sources is a visit.
                        Some(all) => all.sources.get(index).map(|source| source.0).into_iter().collect(),
                        None => vec![objective.monster],
                    };
                    for source in sources.into_iter().filter(|&source| source != 0) {
                        let counts = game.rule(id).credited_by(source).iter().any(|&(at, chance)| at == index && chance > 0);
                        // A captured monster is the objective itself, and a dead one is of no use.
                        if !counts && captive::of(id).is_none() {
                            return Err(format!("{source} does not count for {index}"));
                        }
                    }
                }
                game.fulfil(id);
            }
            let ready_marker = |game: &Game| {
                game.player::<QuestJournal, _>(|journal| {
                    let rule = game.rule(id);
                    let guide = rule.guidance_in(journal, level, quest_day(), 25000)?;
                    (guide.marker.id == id && guide.marker.kind == 3 && guide.monster.is_none()
                        && rule.turn_in_markers.contains(&guide.marker)).then_some(guide.marker)
                })
            };
            let marker = ready_marker(game).ok_or_else(|| format!("missing ready marker for {id}"))?;
            // Whoever signs out loses a captured monster.
            if captive::of(id).is_none() {
                game.relog();
                if ready_marker(game) != Some(marker) {
                    return Err(format!("lost turn-in marker after reconnect for {id}"));
                }
            }
            game.equip(id);
            let receivers = more.map_or(vec![definition.turn_in], |more| more.receivers.to_vec());
            for &npc in &receivers {
                game.talk_about(npc, id);
                if game.offered() != Some(QuestTransition::Complete) {
                    return Err(format!("{npc} does not take it: {:?}", game.page()));
                }
            }
            let earned = |game: &Game| total_exp(game.player::<Leveled, _>(Leveled::current_level), game.player::<Experienced, _>(Experienced::experience));
            let (exp, sp, gold) = (earned(game), game.player::<SP, _>(SP::current), game.stored.gold);
            let receiver = receivers[receivers.len() - 1];
            game.turn_in(id, receiver);
            let mut wrong = Vec::new();
            // Nobody rises above the cap.
            // The bar of the last level fills up too, but not beyond its end.
            let due = definition.exp.min(total_exp(cap(id) + 1, 0) - exp);
            let gained = earned(game) - exp;
            if gained != due {
                wrong.push(format!("EXP {gained} instead of {due}"));
            }
            // The audit brings everything that these quests take, so they pay the highest step.
            let due = game.rule(id).skill_points() + more.map_or(0, |more| more.sp_exp / 400) + pages::pay_steps(id).last().map_or(0, |step| step.1);
            let gained = game.player::<SP, _>(SP::current) - sp;
            if gained != due {
                wrong.push(format!("SP {gained} instead of {due}"));
            }
            let due = if id == 222 && level > 70 { gold - 10_000 } else { gold + game.rule(id).gold_reward() };
            if game.stored.gold != due {
                wrong.push(format!("gold {} instead of {due}", game.stored.gold));
            }
            let bag: BTreeMap<u32, u16> = game.stored.bag.values().copied().collect();
            let due = match more.map(|more| more.choices(race)).filter(|choices| !choices.is_empty()) {
                Some(choices) => Some((choices[0].0, 1)),
                None => definition.item_reward,
            };
            let due: BTreeMap<u32, u16> = due.into_iter().chain(more.iter().flat_map(|more| more.gifts()).copied())
                .chain(pages::handout(id)).collect();
            if bag != due {
                wrong.push(format!("bag {bag:?} instead of {due:?}"));
            }
            // A second time pays nothing.
            let before = (earned(game), game.player::<SP, _>(SP::current), game.stored.gold, game.stored.bag.clone());
            game.choose(FIRST_CHOICE);
            game.send(SelectQuestReward { quest: id, choices: vec![] });
            game.save();
            game.relog();
            game.equip(id);
            game.talk(receiver);
            if game.offered() == Some(QuestTransition::Complete) && names(game, id) || game.open_writes() > 0 {
                wrong.push("can be handed in twice".into());
            }
            if (game.stored.gold, &game.stored.bag) != (before.2, &before.3) {
                wrong.push("the second time pays".into());
            }
            if matches!(game.rule(id).limit(), QuestLimit::Once | QuestLimit::Daily) {
                for npc in givers(game.rule(id)) {
                    game.talk(npc);
                    // After 307 Leebaek still opens the way to ShinMoo, until 308 is done.
                    let way = id == 307 && game.offered() == Some(QuestTransition::Exchange);
                    if names(game, id) && !way {
                        wrong.push(format!("{npc} offers it again"));
                    }
                }
            }
            if wrong.is_empty() { Ok(()) } else { Err(wrong.join("; ")) }
        });
    }

    /// Each gift of the Goods Suppliers, once each and wearable by who gets it.
    fn gifts(&mut self, id: u32, race: Race, woman: bool) {
        let offer = supplier::offer(id).unwrap();
        let level = self.game.rule(id).data.level.max(1);
        self.game.woman = woman;
        let choices = offer.choices(model(race, woman));
        if choices.is_empty() {
            self.fault(race, id, "no gift for this gender");
        }
        for (index, gift) in choices.iter().enumerate() {
            let vendor = offer.vendors[index % 3];
            self.part("supplier gift", race, id, |audit| {
                let game = &mut audit.game;
                game.level = level;
                game.join(id, race);
                game.talk_about(vendor, id);
                if choices.len() > 1 {
                    game.choose(FIRST_CHOICE + index as u8);
                } else {
                    game.choose(FIRST_CHOICE);
                }
                if game.open_writes() == 0 {
                    game.choose(FIRST_CHOICE);
                }
                assert_eq!(game.open_writes(), 1, "{}: {:?}", gift.label, game.page());
                assert!(matches!(game.answer(false), QuestWriteResult::Saved(_)));
                let held = game.stored.bag.clone();
                if held.is_empty() {
                    return Err(format!("{}: nothing in the bag", gift.label));
                }
                for vendor in offer.vendors {
                    game.talk(vendor);
                    if names(game, id) {
                        return Err(format!("{vendor} gives it twice"));
                    }
                }
                let code = WorldData::character_code(model(race, woman)).unwrap();
                // A set holds pieces for the levels up to the next gift.
                let next = [8, 16, 24, 32, 42, 52, 64, 76].into_iter().find(|&next| next > level).unwrap_or(LEVEL + 1) - 1;
                let known = MasteryKnowledge::new(&masteries(race).map(|id| (id, next)).collect::<Vec<_>>());
                let wearer = Wearer::from_model(next, race, code, Some(&known));
                for &(item, _) in held.values() {
                    let piece = supplier::equipment(item).unwrap();
                    let name = piece.reference.common.id.to_string();
                    let mut bag = Inventory::new(109);
                    bag.add_item(piece).unwrap();
                    let from = bag.items().next().unwrap().0;
                    // A shield needs its weapon, which is not part of the gift.
                    let fits = (0..13).filter(|slot| *slot != 8).filter_map(|slot| bag.slot_from_raw(slot).ok())
                        .any(|slot| plan_move(&mut bag.preview(), wearer, from, slot, 1).is_ok());
                    if !fits && !name.contains("SHIELD") {
                        return Err(format!("{name} cannot be worn at level {next}"));
                    }
                }
                Ok(())
            });
        }
    }
}

fn audit(race: Race) {
    let media = open("SILKROAD_MEDIA_PK2");
    // Both races share the loaded world.
    static LOADED: Mutex<()> = Mutex::new(());
    let (npcs, rules, mesh) = {
        let _one = LOADED.lock();
        WorldData::load_data_from(&media).unwrap();
        crate::game::caves::load(&media).unwrap();
        let mut npcs: NpcPositionList = NpcPosition::from(&media).unwrap().into();
        crate::game::quest_places::add(&GameConfig::default().systems, &mut npcs);
        let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |_| true).unwrap();
        crate::game::egypt_temple::place_haroeris(&GameConfig::default(), &mut npcs, &mesh);
        let rules = StarterQuests::from_world(&npcs, &mesh, true);
        (npcs, rules, mesh)
    };
    let ids: Vec<u32> = all_rules().map(|rule| rule.id).filter(|&id| audited(id)).collect();
    let missing: Vec<u32> = ids.iter().copied().filter(|&id| rules.by_id(id).is_none_or(|quest| !quest.can_offer(cap(id)))).collect();
    assert!(missing.is_empty(), "not offered to anybody: {missing:?}");

    let mut audit = Audit { game: Game::new(rules.0), published: Published::read(&media), faults: vec![], checks: BTreeMap::new() };
    use EntityRarityType::*;
    audit.game.rarities = [Normal, Champion, Giant, Elite].into_iter()
        .flat_map(|kind| [EntityRarity::new(false, kind), EntityRarity::new(true, kind)]).collect();

    // Where the people and the monsters are.
    let ground = crate::ext::Navmesh::from(mesh);
    let stands = |spawn: &NpcPosition| {
        let place = LocalPosition(spawn.region.into(), Vector3::new(spawn.x, spawn.y, spawn.z)).to_global();
        ground.dungeon_floor(place).or_else(|| ground.walkable_height(place.to_location())).is_some()
    };
    let bosses = crate::game::unique::placed_for_test(&ground);
    let appears = |id: u32| {
        let monster = WorldData::characters().find_id(id).unwrap();
        bosses.contains(&id) || npcs.positions_of(id).any(|spawn| {
            (crate::world::spawning::is_nest(&spawn, monster) || crate::game::instance::is_god(&spawn, monster)
                || crate::game::instance::is_ruler(&spawn, monster) || crate::game::egypt_temple::in_shrine(spawn.region.into())) && stands(spawn)
        })
    };
    // The chain of quests that this race can go through, from the first one on.
    let mut done = BTreeSet::new();
    loop {
        let before = done.len();
        for id in &ids {
            let rule = audit.game.rule(*id).definition;
            if rule.allowed(race) && (rule.previous.is_empty() || rule.previous.iter().any(|id| done.contains(id))) {
                done.insert(*id);
            }
        }
        if done.len() == before {
            break;
        }
    }
    let (mut own, mut other) = (0, 0);
    for &id in &ids {
        audit.game.woman = false;
        audit.refusals(id, race);
        if !audit.game.rule(id).definition.allowed(race) {
            other += 1;
            continue;
        }
        own += 1;
        audit.data(id, race);
        if !done.contains(&id) && supplier::offer(id).is_none() {
            audit.fault(race, id, "no way through the earlier quests");
        }
        let rule = audit.game.rule(id);
        let (definition, more) = (rule.definition, rule.more);
        let mut people = givers(rule);
        people.extend(more.map_or(vec![definition.turn_in], |more| more.receivers.to_vec()));
        people.extend(more.iter().flat_map(|more| more.visits).flat_map(|visit| visit.npcs));
        let monsters: Vec<u32> = definition.collection.iter().flat_map(|all| all.sources).map(|source| source.0)
            .chain(definition.monsters.iter().map(|monster| monster.0).filter(|_| definition.collection.is_none()))
            .chain(more.iter().flat_map(|more| more.also).map(|also| also.0))
            // The Test Arena, the rituals and the bell bring these.
            .filter(|&id| id != 0 && !((23473..=23483).contains(&id) && npcs.positions_of(id).next().is_none())).collect();
        for npc in people.into_iter().filter(|&npc| npc != 0).collect::<BTreeSet<_>>() {
            let mask = WorldData::character_code(npc).map_or(0, |code| WorldData::npc_option_mask(npc, code));
            // ShinMoo only stands in his scene, see instance/scene_tests.rs.
            if npc != crate::game::instance::SHINMOO && !npcs.positions_of(npc).any(|spawn| stands(spawn)) {
                audit.fault(race, id, format!("{npc} stands nowhere"));
            }
            if mask & 1 << NPC_MENU_BIT_TALK_START == 0 {
                audit.fault(race, id, format!("{npc} does not talk"));
            }
        }
        for monster in monsters.into_iter().collect::<BTreeSet<_>>() {
            if !appears(monster) {
                audit.fault(race, id, format!("{monster} does not appear"));
            }
        }
        if let Some(more) = more.filter(|more| !more.select.is_empty()) {
            for (item, _) in more.choices(race) {
                let country = WorldData::items().find_id(item).unwrap().common.country;
                if country != race_origin(race) {
                    audit.fault(race, id, format!("the choice {item} belongs to the other race"));
                }
            }
        }
        if supplier::offer(id).is_some() {
            for woman in [false, true] {
                audit.gifts(id, race, woman);
            }
            continue;
        }
        // Men and women take turns, and every job quest is played in both modes.
        let woman = id % 2 == 0;
        audit.play(id, race, woman, false);
        if more.and_then(|more| more.job.as_ref()).is_some_and(|job| job.modes) {
            audit.play(id, race, woman, true);
        }
    }
    println!("{}: {own} quests of its own, {other} of the other race, {:?}, {} faults", label(race), audit.checks, audit.faults.len());
    assert!(audit.faults.is_empty(), "\n{}\n", audit.faults.join("\n"));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn every_quest_works_for_a_chinese_character() {
    audit(Race::Chinese);
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn every_quest_works_for_a_european_character() {
    audit(Race::European);
}

/// The quests that `tools/leveling_estimate.py` counts with. To write docs/leveling-quests.tsv again:
/// `LEVELING_QUESTS=<file> cargo test -p silkroad-agent the_quests_for_the_levelling_estimate -- --ignored`.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_quests_for_the_levelling_estimate() {
    use std::fmt::Write;
    let media = open("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    crate::game::caves::load(&media).unwrap();
    let npcs: NpcPositionList = NpcPosition::from(&media).unwrap().into();
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |_| true).unwrap();
    let rules = StarterQuests::from_world(&npcs, &mesh, true);
    let mut table = String::from("quest\tcode\tlevel\trace\tjob\tlimit\tprevious\tkills\tboss_kills\texp\tsp\n");
    let mut written = 0;
    for quest in rules.0.iter().filter(|quest| quest.can_offer(140) && audited(quest.id())) {
        let definition = quest.definition;
        // The kills until every objective is full, with the chance of each item.
        let (mut kills, mut bosses) = (0., 0.);
        for (index, objective) in quest.objectives.iter().enumerate() {
            let sources: Vec<u32> = match &definition.collection {
                Some(all) if all.items.len() == 1 => all.sources.iter().map(|source| source.0).collect(),
                Some(all) => all.sources.get(index).map(|source| source.0).into_iter().collect(),
                None => vec![objective.monster],
            };
            // Bosses that come back after minutes or hours. A quest that also takes an ordinary monster is none.
            let boss = !sources.is_empty() && sources.iter().all(|&source| {
                WorldData::characters().find_id(source).is_some_and(|monster| crate::game::unique::has_timer(monster.rarity.kind()))
            });
            let chance = sources.into_iter().filter(|&source| source != 0).flat_map(|source| quest.credited_by(source))
                .filter(|&(at, _)| at == index).map(|(_, chance)| chance).max().unwrap_or(0);
            if chance > 0 {
                *(if boss { &mut bosses } else { &mut kills }) += f64::from(objective.needed) * 100. / f64::from(chance);
            }
        }
        let race = definition.race.map_or("both", label);
        let job = quest.more.and_then(|more| more.job.as_ref()).is_some();
        let previous: Vec<_> = definition.previous.iter().map(u32::to_string).collect();
        writeln!(table, "{}\t{}\t{}\t{race}\t{job}\t{:?}\t{}\t{kills:.0}\t{bosses:.0}\t{}\t{}", definition.id, definition.code, quest.data.level.max(1),
            quest.limit(), previous.join(","), definition.exp, quest.skill_points()).unwrap();
        written += 1;
    }
    assert!(written > 800, "{written}");
    if let Some(file) = std::env::var_os("LEVELING_QUESTS") {
        std::fs::write(file, table).unwrap();
    }
}
