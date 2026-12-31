//! Real skills from the 1.696 data between two or three connections: the request
//! of one client, whole frames, and what everybody has and hears afterwards.
use super::*;
use crate::event::DamageReceiveEvent;
use crate::game::{damage::handle_damage, hawk, pulses, revival};
use silkroad_game_base::BadStatusType;
use silkroad_protocol::inventory::AmmunitionUpdate;
use silkroad_protocol::party::PartyInvitation;

/// Skill, source, target and amount of every hit.
#[derive(Resource, Default)]
struct Hits(Vec<(u32, u32, u32, u32)>);

fn note(mut events: MessageReader<DamageReceiveEvent>, mut hits: ResMut<Hits>) {
    for event in events.read() {
        let amount = event.hits.iter().map(|hit| hit.amount).sum();
        hits.0.push((event.attack.skill.ref_id, event.source.1.unique_id, event.target.1.unique_id, amount));
    }
}

fn field() -> World_ {
    load();
    field_with_loaded_data()
}

fn field_with_loaded_data() -> World_ {
    let mut world = world();
    world.app.insert_resource(Navmesh::flat_for_test(at(0.).location().region()))
        .init_resource::<Hits>()
        .add_systems(Update, (
            crate::game::hostility::tempted.before(AgentSet::Transition),
            pulses::tick.before(tick_status_and_buffs),
            hawk::strike.after(AgentSet::Execute).before(handle_damage),
            note.after(handle_damage),
        ));
    world
}

/// The packets that matter here, as text. Ammunition and party windows are known too.
fn heard(who: &Person) -> Vec<String> {
    std::iter::from_fn(|| who.peer.sent()).filter_map(|packet| {
        macro_rules! text {
            ($($kind:ty),*) => { $(if let Some(known) = packet.as_packet::<$kind>() { return Some(format!("{known:?}")); })* };
        }
        text!(PerformActionUpdate, SkillRelease, PerformActionResponse, EntityBarsUpdate, BuffAdded, TimedItemBuffAdded,
            SingleBuffRemoved, GroupEntitySpawnData, TargetEntityResponse, PartyInvitation, AmmunitionUpdate);
        None
    }).collect()
}

impl World_ {
    fn uid(&self, who: Entity) -> u32 {
        self.app.world().get::<GameEntity>(who).unwrap().unique_id
    }

    fn strong(&mut self, uid: u32, x: f32) -> Person {
        let person = self.join(uid, x);
        self.app.world_mut().entity_mut(person.entity).insert((Health::new(1_000_000), Mana::with_max(1_000_000)));
        person
    }

    fn party(&mut self, members: &[&Person]) {
        let members: Vec<_> = members.iter().map(|person| person.entity).collect();
        self.app.insert_resource(Parties::for_test(&members, 0));
    }

    fn run(&mut self, ms: u64) {
        for _ in 0..ms / 20 { self.step(20); }
    }

    /// Learns the skill, asks for it as the client does and waits until it is over.
    fn cast(&mut self, who: &Person, skill: &RefSkillData, target: Option<Entity>) {
        teach(self, who.entity, skill);
        self.app.world_mut().get_mut::<Player>(who.entity).unwrap().timers = Default::default();
        let target = target.map_or(ActionTarget::None, |target| ActionTarget::Entity(self.uid(target)));
        self.act(who, DoActionType::UseSkill { ref_id: skill.ref_id, target });
        self.run(3_500);
    }

    /// Casts until its state sticks, because no state is certain.
    fn afflict(&mut self, who: &Person, skill: &RefSkillData, target: Entity, state: BadStatusType) {
        for _ in 0..40 {
            self.cast(who, skill, Some(target));
            if self.status(target).bad_status.has(state) { return; }
        }
        panic!("{} never sticks", skill.id);
    }

    fn hp(&self, who: Entity) -> u32 {
        self.app.world().get::<Health>(who).unwrap().current_health
    }

    fn hurt(&mut self, who: Entity, amount: u32) {
        self.app.world_mut().get_mut::<Health>(who).unwrap().reduce(amount);
    }

    fn aims_at(&self, who: Entity) -> Option<Entity> {
        self.app.world().get::<GoalTracker>(who).unwrap().attack_target()
    }

    fn hits_of(&self, skill: &RefSkillData) -> Vec<(u32, u32, u32)> {
        self.app.world().resource::<Hits>().0.iter().filter(|hit| hit.0 == skill.ref_id).map(|hit| (hit.1, hit.2, hit.3)).collect()
    }
}

fn mentions(lines: &[String], what: &str, skill: &RefSkillData) -> bool {
    lines.iter().any(|line| line.contains(what) && line.contains(&skill.ref_id.to_string()))
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_heals_reach_the_friend_or_the_party_in_reach_and_nobody_else() {
    let mut world = field();
    let [cleric, friend, far, stranger] = [(1, 0.), (2, 50.), (3, 280.), (4, 60.)].map(|(uid, x)| world.join(uid, x));
    world.app.world_mut().entity_mut(cleric.entity).insert(Mana::with_max(1_000_000));
    world.party(&[&cleric, &friend, &far]);
    world.run(40);
    for person in [&cleric, &friend, &far, &stranger] {
        world.hurt(person.entity, 900);
        heard(person);
    }
    let single = skill("SKILL_EU_CLERIC_HEALA_TARGET_A_01");
    world.cast(&cleric, single, Some(friend.entity));
    let after = [&cleric, &friend, &far, &stranger].map(|person| world.hp(person.entity));
    assert!(after[1] > 100 && [after[0], after[2], after[3]] == [100; 3], "{after:?}");
    for person in [&cleric, &friend, &stranger] {
        let lines = heard(person);
        assert!(mentions(&lines, "Success", single) && lines.iter().any(|line| line.starts_with("Success { instance")), "{lines:?}");
    }
    let group = skill("SKILL_EU_CLERIC_HEALA_GROUP_A_01");
    world.cast(&cleric, group, None);
    let more = [&cleric, &friend, &far, &stranger].map(|person| world.hp(person.entity));
    assert!(more[0] > 100 && more[1] > after[1] && [more[2], more[3]] == [100; 2], "{more:?}");
    // In a panic the friend receives half of the same heal.
    let gain = |world: &mut World_, panic: bool| {
        let lost = world.hp(friend.entity) - 100;
        world.hurt(friend.entity, lost);
        if panic {
            world.status(friend.entity).bad_status.apply(BadStatusType::Panic, 30_000, 0, 1, 4);
            world.status(friend.entity).bad_status.set_amount(BadStatusType::Panic, 50);
        }
        world.cast(&cleric, single, Some(friend.entity));
        world.hp(friend.entity) - 100
    };
    let (whole, part) = (gain(&mut world, false), gain(&mut world, true));
    assert!(whole > 10 && whole / 2 == part, "{whole} {part}");
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_resurrection_asks_the_fallen_player_up_to_its_level() {
    load();
    let raise = skill("SKILL_EU_CLERIC_REBIRTHA_TARGET_A_01");
    for (level, asked) in [(30, true), (31, false)] {
        let mut world = field();
        let (cleric, fallen) = (world.strong(1, 0.), world.join(2, 50.));
        let watcher = world.join(3, 80.);
        world.party(&[&cleric, &fallen]);
        world.run(40);
        world.hurt(fallen.entity, 1_000);
        world.app.world_mut().entity_mut(fallen.entity).insert((Leveled::new(level, level), Dead));
        [&cleric, &fallen, &watcher].map(heard);
        world.cast(&cleric, raise, Some(fallen.entity));
        let prompts = |who: &Person| heard(who).iter().filter(|line| line.contains("Resurrection")).count();
        assert_eq!([&cleric, &fallen, &watcher].map(prompts), [0, usize::from(asked), 0], "level {level}");
        let now = world.app.world().resource::<Time>().elapsed();
        assert_eq!(world.app.world().resource::<revival::Offers>().has_prompt(fallen.entity, now), asked);
        assert_eq!(world.hp(fallen.entity), 0, "nobody rises without a yes");
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_hawk_strikes_the_aim_of_its_archer_in_its_rhythm() {
    load();
    let call = skill("SKILL_CH_BOW_CALL_B_01");
    let mut world = field();
    let [archer, enemy, bystander] = [(1, 0.), (2, 60.), (3, 62.)].map(|(uid, x)| world.strong(uid, x));
    world.run(40);
    world.cast(&archer, call, None);
    assert!(mentions(&heard(&enemy), "", call), "the enemy sees the hawk called");
    // The hawk stays only with a bow, and the archer needs arrows to aim.
    teach(&mut world, archer.entity, skill("SKILL_CH_BOW_BASE_01"));
    let arrows = Item {
        magic: [0; 11], advanced: 0, sockets: [-1; 3], reference: WorldData::items().iter()
            .find(|item| item.common.type_id == silkroad_definitions::TypeId(3, 3, 4, 1)).unwrap(), variance: None,
        type_data: ItemTypeData::Consumable { amount: 200 },
    };
    world.app.world_mut().get_mut::<PlayerInventory>(archer.entity).unwrap()
        .set_item(MainInventorySlot::from_raw(7).unwrap(), arrows).unwrap();
    world.run(10_000);
    assert!(world.hits_of(call).is_empty(), "it waits for an aim");
    world.act(&archer, DoActionType::Attack { target: ActionTarget::Entity(2) });
    world.run(10_600);
    let hits = world.hits_of(call);
    assert!((3..=4).contains(&hits.len()) && hits.iter().all(|&hit| hit == (1, 2, 255)), "{hits:?}");
    assert!(world.hp(enemy.entity) < 1_000_000 && world.hp(bystander.entity) == 1_000_000);
    // The fight is over for the enemy, so it is for the hawk.
    world.app.world_mut().entity_mut(enemy.entity).insert(FreePvp::default());
    world.run(10_000);
    assert_eq!(world.hits_of(call).len(), hits.len());
}

/// The last arrow leaves the hand, the reserve takes its place and the archer goes on shooting.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_archer_reloads_from_the_bag_and_stops_without_a_reserve() {
    use silkroad_protocol::inventory::{InventoryOperationResponseData as Moved, InventoryOperationResult};
    load();
    let mut world = field();
    let (archer, enemy) = (world.strong(1, 0.), world.strong(2, 60.));
    world.run(40);
    teach(&mut world, archer.entity, skill("SKILL_CH_BOW_BASE_01"));
    let arrows = |amount| Item {
        magic: [0; 11], advanced: 0, sockets: [-1; 3], reference: WorldData::items().find_id(62).unwrap(), variance: None,
        type_data: ItemTypeData::Consumable { amount },
    };
    let slot = |raw| MainInventorySlot::from_raw(raw).unwrap();
    {
        let mut bag = world.app.world_mut().get_mut::<PlayerInventory>(archer.entity).unwrap();
        // Nothing in the hand at first, as after a shot before this rule.
        for (raw, amount) in [(20, 2), (22, 1)] { bag.set_item(slot(raw), arrows(amount)).unwrap(); }
    }
    while archer.peer.sent().is_some() {}
    world.act(&archer, DoActionType::Attack { target: ActionTarget::Entity(2) });
    world.run(15_000);
    let seen: Vec<_> = std::iter::from_fn(|| archer.peer.sent()).filter_map(|packet| {
        if let Some(count) = packet.as_packet::<AmmunitionUpdate>() { return Some((0, count.remaining)); }
        match packet.as_packet::<InventoryOperationResult>()? {
            InventoryOperationResult::Success(Moved::UpdateSlots { source_slot, target_slot: 7, amount, .. }) => Some((*source_slot, *amount)),
            other => panic!("{other:?}"),
        }
    }).collect();
    assert_eq!(seen, [(20, 2), (0, 1), (0, 0), (22, 1), (0, 0)]);
    let bag = world.app.world().get::<PlayerInventory>(archer.entity).unwrap();
    assert!([7, 20, 22].iter().all(|&raw| bag.get_item_at(slot(raw)).is_none()));
    assert_eq!(world.aims_at(archer.entity), None, "without arrows the attack ends");
    assert!(world.hp(enemy.entity) < 1_000_000);
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_warlock_damage_over_time_runs_its_time_and_ends_with_the_fight() {
    load();
    let burn = skill("SKILL_EU_WARLOCK_DOTA_BURN_A_01");
    for ends_early in [false, true] {
        let mut world = field();
        let [warlock, enemy, bystander] = [(1, 0.), (2, 60.), (3, 62.)].map(|(uid, x)| world.strong(uid, x));
        world.run(40);
        heard(&enemy);
        teach(&mut world, warlock.entity, burn);
        world.act(&warlock, DoActionType::UseSkill { ref_id: burn.ref_id, target: ActionTarget::Entity(2) });
        world.run(3_000);
        // Its first blow is the opener of an ordinary attack. Stop that one here.
        world.app.world_mut().get_mut::<GoalTracker>(warlock.entity).unwrap().reset();
        let begun = world.hits_of(burn).len();
        assert!(begun >= 1, "nothing landed");
        assert!(mentions(&heard(&enemy), "", burn));
        if ends_early {
            world.app.world_mut().entity_mut(enemy.entity).insert(FreePvp::default());
        }
        world.run(20_000);
        let hits = world.hits_of(burn);
        assert!(hits.iter().all(|hit| hit.0 == 1 && hit.1 == 2), "{hits:?}");
        // 12 seconds in steps of 2, the first with the blow.
        assert_eq!(hits.len(), if ends_early { begun } else { 6 }, "{hits:?}");
        assert_eq!(world.hp(bystander.entity), 1_000_000);
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_taunt_turns_a_monster_from_one_player_to_the_other() {
    load();
    let taunt = skill("SKILL_EU_WARRIOR_FRENZYA_TOUNT_A_01");
    let mut world = field();
    let (mage, warrior) = (world.strong(1, 0.), world.strong(2, 40.));
    let mob = world.mob(9, 60.);
    world.app.world_mut().entity_mut(mob).insert(Health::new(1_000_000));
    world.run(40);
    world.hit(mage.entity, mob, 500);
    world.run(200);
    assert_eq!(world.aims_at(mob), Some(mage.entity));
    heard(&mage);
    world.cast(&warrior, taunt, Some(mob));
    assert_eq!(world.aims_at(mob), Some(warrior.entity));
    assert!(mentions(&heard(&mage), "", taunt), "the other player sees the shout");
    assert_eq!(world.hits_of(taunt).iter().map(|hit| hit.2).sum::<u32>(), 0, "it hurts nobody");
    // More damage than the points of the shout wins it back.
    world.hit(mage.entity, mob, 100_000);
    world.run(200);
    assert_eq!(world.aims_at(mob), Some(mage.entity));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_charge_moves_the_warrior_for_everybody() {
    load();
    let charge = skill("SKILL_EU_WARRIOR_FRENZYA_TOUNT_SPRINT_A_01");
    let mut world = field();
    let [warrior, enemy, watcher] = [(1, 0.), (2, 75.), (3, 40.)].map(|(uid, x)| world.strong(uid, x));
    world.run(40);
    [&warrior, &enemy, &watcher].map(heard);
    teach(&mut world, warrior.entity, charge);
    world.act(&warrior, DoActionType::UseSkill { ref_id: charge.ref_id, target: ActionTarget::Entity(2) });
    world.run(200);
    let place = |world: &World_, who: &Person| world.app.world().get::<Position>(who.entity).unwrap().position().0.x - 10_000.;
    assert!((place(&world, &warrior) - 55.).abs() < 1., "{}", place(&world, &warrior));
    for person in [&warrior, &enemy, &watcher] {
        let lines = heard(person);
        assert_eq!(lines.iter().filter(|line| line.contains("Charge {")).count(), 1, "{lines:?}");
    }
    assert!(!world.hits_of(charge).is_empty());
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_scorn_turns_the_victim_to_the_rogue_for_its_time() {
    load();
    let scorn = skill("SKILL_EU_ROG_STEALTHA_CHANGE_A_01");
    let mut world = field();
    let [rogue, victim, prey] = [(1, 0.), (2, 60.), (3, 100.)].map(|(uid, x)| world.strong(uid, x));
    teach(&mut world, victim.entity, strike());
    world.run(40);
    world.act(&victim, DoActionType::Attack { target: ActionTarget::Entity(3) });
    world.run(100);
    assert_eq!(world.aims_at(victim.entity), Some(prey.entity));
    [&rogue, &victim, &prey].map(heard);
    teach(&mut world, rogue.entity, scorn);
    world.act(&rogue, DoActionType::UseSkill { ref_id: scorn.ref_id, target: ActionTarget::Entity(2) });
    world.run(200);
    assert_eq!(world.aims_at(victim.entity), Some(rogue.entity));
    for person in [&rogue, &victim, &prey] {
        let lines = heard(person);
        assert!(mentions(&lines, "BuffAdded", scorn), "everybody sees the curse {lines:?}");
        assert!(lines.iter().any(|line| line.contains("scorned_by: 1,")), "it names the rogue {lines:?}");
    }
    world.run(3_500);
    assert!(world.status(victim.entity).buffs.is_empty(), "three seconds");
    assert!(heard(&prey).iter().any(|line| line.contains("SingleBuffRemoved")));
    world.act(&victim, DoActionType::Attack { target: ActionTarget::Entity(3) });
    world.run(100);
    assert_eq!(world.aims_at(victim.entity), Some(prey.entity), "free to choose again");
}

/// The client of the victim closes if Scorn names somebody it does not know.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_scorn_out_of_hiding_shows_the_rogue_first() {
    load();
    let [hiding, scorn] = ["SKILL_EU_ROG_STEALTHA_HIDING_A_01", "SKILL_EU_ROG_STEALTHA_CHANGE_A_05"].map(skill);
    let mut world = field();
    let [rogue, victim] = [(1, 0.), (2, 60.)].map(|(uid, x)| world.strong(uid, x));
    world.run(40);
    world.cast(&rogue, hiding, None);
    assert!(!world.status(rogue.entity).buffs.is_empty());
    heard(&victim);
    teach(&mut world, rogue.entity, scorn);
    world.app.world_mut().get_mut::<Player>(rogue.entity).unwrap().timers = Default::default();
    world.act(&rogue, DoActionType::UseSkill { ref_id: scorn.ref_id, target: ActionTarget::Entity(2) });
    world.run(200);
    let lines = heard(&victim);
    let first = |what: &str| lines.iter().position(|line| line.contains(what));
    let (seen, scorned) = (first("Character {"), first("scorned_by: 1,"));
    assert!(seen.is_some() && scorned.is_some() && seen < scorned, "{lines:?}");
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_temptation_turns_a_monster_on_its_neighbour() {
    load();
    let tempt = skill("SKILL_EU_BARD_FORGETA_TARGET_A_01");
    let mut world = field();
    let (bard, friend) = (world.strong(1, 0.), world.strong(2, 20.));
    let (mob, neighbour) = (world.mob(9, 60.), world.mob(10, 80.));
    for one in [mob, neighbour] {
        world.app.world_mut().entity_mut(one).insert(Health::new(1_000_000));
    }
    world.run(40);
    [&bard, &friend].map(heard);
    world.afflict(&bard, tempt, mob, BadStatusType::Confusion);
    assert_eq!(world.aims_at(mob), Some(neighbour));
    let bit = BadStatusType::Confusion.bit();
    for person in [&bard, &friend] {
        let lines = heard(person);
        assert!(lines.iter().any(|line| line.contains("unique_id: 9,") && line.contains(&format!("effects: {bit}"))), "{lines:?}");
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_down_attack_needs_an_enemy_on_the_ground() {
    load();
    let down = skill("SKILL_CH_SWORD_DOWNATTACK_A_01");
    let mut world = field();
    let (fighter, enemy) = (world.strong(1, 0.), world.strong(2, 10.));
    world.run(40);
    world.cast(&fighter, down, Some(enemy.entity));
    assert!(world.hits_of(down).is_empty(), "the enemy stands");
    heard(&enemy);
    world.status(enemy.entity).bad_status.apply(BadStatusType::KnockDown, 5_000, 0, 1, 1);
    world.cast(&fighter, down, Some(enemy.entity));
    let hits = world.hits_of(down);
    assert_eq!(hits.iter().map(|hit| (hit.0, hit.1)).collect::<Vec<_>>(), [(1, 2)]);
    assert!(mentions(&heard(&enemy), "", down));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_fear_protects_its_wizard_until_it_ends() {
    load();
    let fear = skill("SKILL_EU_WIZARD_PSYCHICA_UNTOUCH_A_01");
    let mut world = field();
    let [wizard, victim, other] = [(1, 0.), (2, 20.), (3, 30.)].map(|(uid, x)| world.strong(uid, x));
    let mob = world.mob(9, 25.);
    world.app.world_mut().entity_mut(mob).insert(Health::new(1_000_000));
    world.run(40);
    for target in [victim.entity, mob] {
        world.afflict(&wizard, fear, target, BadStatusType::Fear);
        world.status(target).bad_status.apply(BadStatusType::Fear, 6_000, 0, 1, 1);
        world.app.world_mut().resource_mut::<Hits>().0.clear();
        if target == victim.entity {
            teach(&mut world, target, strike());
            heard(&victim);
            // Neither a blow, nor a curse, nor a selection.
            world.app.world_mut().write_message(PlayerInputEvent::new(target, TargetEntity { unique_id: 1 }));
            world.act(&victim, DoActionType::Attack { target: ActionTarget::Entity(1) });
            world.run(1_000);
            assert_eq!(world.aims_at(target), None);
            let lines = heard(&victim);
            assert_eq!(lines.iter().filter(|line| line.contains("InvalidTarget")).count(), 2, "{lines:?}");
            let curse = skill("SKILL_EU_WARLOCK_RAZEA_PHYSICAL_A_01");
            world.cast(&victim, curse, Some(wizard.entity));
            assert!(world.status(wizard.entity).bad_status.is_empty());
            world.act(&victim, DoActionType::Attack { target: ActionTarget::Entity(3) });
            world.run(200);
            assert_eq!(world.aims_at(target), Some(other.entity), "everybody else is fair game");
            world.run(2_000);
        } else {
            world.app.world_mut().get_mut::<GoalTracker>(mob).unwrap().switch_goal(AgentGoal::attacking(wizard.entity));
            world.run(4_000);
            assert!(world.app.world().resource::<Hits>().0.iter().all(|hit| (hit.1, hit.2) != (9, 1)));
            world.run(6_000);
        }
        assert!(!world.status(target).bad_status.has(BadStatusType::Fear));
        assert!(world.app.world().resource::<Hits>().0.iter().all(|hit| (hit.1, hit.2) != (2, 1)));
    }
    let blows = world.app.world().resource::<Hits>().0.iter().filter(|hit| (hit.1, hit.2) == (9, 1)).count();
    assert!(blows > 0, "the monster strikes again when the fear is over");
    world.act(&victim, DoActionType::Attack { target: ActionTarget::Entity(1) });
    world.run(200);
    assert_eq!(world.aims_at(victim.entity), Some(wizard.entity));
}

/// A state and a curse that began before the third player came into sight.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_states_and_buffs_reach_a_player_who_arrives_later() {
    load();
    let decay = skill("SKILL_EU_WARLOCK_RAZEA_PHYSICAL_A_01");
    let frenzy = skill("SKILL_EU_WARRIOR_FRENZYA_DAMAGE_A_01");
    let mut world = field();
    let [warlock, warrior, late] = [(1, 0.), (2, 60.), (3, 2_000.)].map(|(uid, x)| world.strong(uid, x));
    world.run(40);
    world.cast(&warrior, frenzy, None);
    world.afflict(&warlock, decay, warrior.entity, BadStatusType::Decay);
    let bit = format!("effects: {}", BadStatusType::Decay.bit());
    let lines = heard(&late);
    assert!(!lines.iter().any(|line| line.contains(&bit)) && !mentions(&lines, "", frenzy), "{lines:?}");
    world.app.world_mut().entity_mut(late.entity).insert(at(100.));
    world.run(100);
    let lines = heard(&late);
    let place = |what: &str| lines.iter().position(|line| line.contains(what)).unwrap_or_else(|| panic!("{what} {lines:?}"));
    let spawn = lines.iter().position(|line| line.contains("GroupEntitySpawnData")).unwrap();
    assert!(lines[spawn].contains(&frenzy.ref_id.to_string()), "the spawn lists the buff");
    assert!(place(&bit) > spawn, "the state follows the body");
    assert_eq!(lines.iter().filter(|line| line.contains(&bit)).count(), 1);
}

/// Marks of the warrior, the fire mage and the wizard work for people who cast nothing.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_stones_hide_their_wearer_and_marks_give_them_away() {
    let stone = WorldData::skills;
    let mut world = field();
    let hides = stone().iter().find(|skill| skill.id == "SKILL_ITEM_ETC_SOCKET_STONE_HD_G_03").unwrap();
    let [wearer, seeker, third] = [(ROGUE, 0.), (2, 30.), (3, 40.)].map(|(uid, x)| world.strong(uid, x));
    world.run(40);
    let ask = |world: &mut World_| {
        world.app.world_mut().get_mut::<Player>(wearer.entity).unwrap().timers = Default::default();
        world.act(&wearer, DoActionType::UseSkill { ref_id: hides.ref_id, target: ActionTarget::None });
        world.run(200);
    };
    ask(&mut world);
    assert!(!world.hidden(wearer.entity), "without the stone");
    teach(&mut world, wearer.entity, strike());
    let mut bag = world.app.world().get::<PlayerInventory>(wearer.entity).unwrap().weapon().cloned().unwrap();
    bag.sockets[0] = hides.ref_id.into();
    let mut worn = PlayerInventory::for_test(45);
    worn.set_item(MainInventorySlot::from_raw(6).unwrap(), bag).unwrap();
    world.app.world_mut().entity_mut(wearer.entity).insert(worn);
    ask(&mut world);
    assert!(world.hidden(wearer.entity) && !world.sees(third.entity, wearer.entity));
    // The stone hides at level 13. No player rank up to 110 marks above 11.
    world.cast(&seeker, skill("SKILL_CH_FIRE_DETECT_B_02"), None);
    assert!(!world.sees(seeker.entity, wearer.entity));
    let mark = stone().iter().filter(|skill| super::super::SightEffect::is_mark(skill))
        .find(|skill| skill.params.iter().any(|param| matches!(param, SkillParam::Extension { tag, values }
            if tag == "dttp" && values[0] == 6 && values[1] >= 13)))
        .expect("a mark that is strong enough");
    let viewers = [&seeker, &third].map(|person| person.entity);
    world.app.world_mut().write_message(super::super::MarkAround { caster: seeker.entity, skill: mark });
    world.run(100);
    assert!(viewers.iter().all(|&viewer| world.sees(viewer, wearer.entity)), "{}", mark.id);
}

/// Learn every rank through the server's level cap, including the prerequisites
/// in earlier books. Use the same skill requests as a connected character.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to an official local archive"]
fn packed_recovery_ranks_and_effects() {
    use crate::comp::{mastery::MasteryKnowledge, player::CharacterRace};
    use silkroad_game_base::Race;
    use silkroad_protocol::skill::{LearnSkill, LearnSkillResponse};

    let mut game = field();
    let student = game.join(1, 0.);
    game.app.add_message::<PlayerInputEvent<LearnSkill>>()
        .add_systems(Update, crate::game::mastery::learn_skill);
    game.app.world_mut().entity_mut(student.entity).insert((
        CharacterRace::from(Race::Chinese), Leveled::new(110, 110),
        MasteryKnowledge::new(&[(276, 110)]), SP::new(10_000_000), SkillBook::new(&[]),
    ));
    let mut ranks: Vec<_> = WorldData::skills().iter().filter(|s|
        s.mastery.map(|m| m.get()) == Some(276) && s.mastery_level.is_none_or(|x| x.get() <= 110)
    ).collect();
    ranks.sort_by_key(|s| (s.mastery_level, s.group, s.level));
    let mut books = std::collections::BTreeMap::new();
    let mut failed = Vec::new();
    let mut cost = 0;
    for s in &ranks {
        game.app.world_mut().write_message(PlayerInputEvent::new(student.entity, LearnSkill(s.ref_id)));
        game.step(20);
        let ok = std::iter::from_fn(|| student.peer.sent()).any(|p| matches!(
            p.into_packet::<LearnSkillResponse>(), Ok(LearnSkillResponse::Success(id)) if id == s.ref_id
        ));
        if !ok {
            failed.push(format!("learn {}", s.id));
        } else {
            cost += s.sp;
            books.insert(s.group, *s);
        }
    }
    assert_eq!(game.app.world().get::<SP>(student.entity).unwrap().current(), 10_000_000 - cost);
    assert!(!books.is_empty(), "missing Recovery mastery in the skill catalog");
    let saved = game.app.world().get::<SkillBook>(student.entity).unwrap();
    assert_eq!(saved.entries().count(), books.len());
    assert!(books.values().all(|s| saved.knows_rank(s.group, s.level)));
    println!("Recovery {} ranks, {} books, {} SP", ranks.len(), books.len(), cost);
    for s in books.into_values() {
        let ok = recovery_effect(s);
        println!("Recovery {} {} {} {}", s.group, s.level, s.id, ok);
        if !ok { failed.push(format!("cast {}", s.id)); }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

fn recovery_effect(s: &'static RefSkillData) -> bool {
    if matches!(s.type_, SkillType::Passive) {
        return build_skill_buff(s, 1, 1000, 1000).bonus_mp > 0;
    }
    let mut game = field_with_loaded_data();
    let (caster, friend) = (game.strong(1, 0.), game.strong(2, 20.));
    let (a, b) = (caster.entity, friend.entity);
    let hostile = s.target.contains(TargetOption::ENEMY_PLAYER);
    let revive = s.id.contains("RESURRECTION") || s.id.contains("REBIRTH");
    if !hostile { game.party(&[&caster, &friend]); }
    game.app.world_mut().entity_mut(a).insert(Leveled::new(110, 110));
    game.app.world_mut().entity_mut(b).insert(Leveled::new(10, 10));
    game.run(40);
    game.hurt(a, 500_000);
    game.hurt(b, if revive { 1_000_000 } else { 500_000 });
    game.app.world_mut().get_mut::<Mana>(b).unwrap().current_mana = 100;
    if revive { game.app.world_mut().entity_mut(b).insert(Dead); }
    if s.id.contains("CURE") {
        game.status(b).bad_status.apply(BadStatusType::Poison, 60_000, 0, 1, 4);
    }
    let target = s.requires_target.then_some(b);
    if hostile {
        if let Some((state, ..)) = crate::game::status::extract_skill_debuffs(s).first().copied() {
            for _ in 0..40 {
                game.cast(&caster, s, target);
                if game.status(b).bad_status.has(state) { return true; }
            }
            return false;
        }
    }
    game.cast(&caster, s, target);
    if revive {
        use crate::game::{prompts, recovery};
        use silkroad_protocol::party::InvitationAnswer;
        use silkroad_protocol::world::WorldReset;
        // The longest preparation and cast take the full 3500 ms of cast().
        // Allow the release and subsequent synchronization frames to run.
        game.run(1000);
        let now = game.app.world().resource::<Time>().elapsed();
        if !game.app.world().resource::<revival::Offers>().has_prompt(b, now)
            || game.hp(b) != 0 || !heard(&friend).iter().any(|line| line.contains("Resurrection"))
        {
            return false;
        }
        game.app.add_message::<PlayerInputEvent<RebirthRequest>>()
            .add_message::<prompts::Reply>()
            .add_systems(Update, recovery::begin_recovery);
        game.app.world_mut().write_message(prompts::Reply {
            player: b, owner: prompts::Owner::Revival, input: InvitationAnswer::Accept { answer: 1 },
        });
        game.step(20);
        let Some(cast) = revival::Cast::new(s, 2, 110) else { return false };
        let revival::Restore(flat, percent, ..) = cast.restore.vitals;
        let max = game.app.world().get::<Health>(b).unwrap().max_health;
        let hp = revival::Restore::points(flat, percent, max);
        println!("Revival {} group={} restored HP {hp}/{max}", s.group, cast.group);
        return hp > 0 && cast.group == s.id.contains("REBIRTH_GROUP")
            && game.app.world().get::<recovery::Recovery>(b).is_some_and(|r| r.revives_for_test())
            && !game.app.world().resource::<revival::Offers>().has_prompt(b, now)
            && std::iter::from_fn(|| friend.peer.sent()).any(|p| p.as_packet::<WorldReset>().is_some());
    }
    if s.id.contains("CURE") { return !game.status(b).bad_status.has(BadStatusType::Poison); }
    if s.id.contains("CYCLE") { game.run(5000); }
    if s.id.contains("MANA_CYCLE") { return game.app.world().get::<Mana>(b).unwrap().current_mana > 100; }
    if s.id.contains("SELFHEAL") { return game.hp(a) > 500_000 && game.hp(b) == 500_000; }
    if s.id.contains("HEAL") || s.id.contains("RECOVERY_QUICK") { return game.hp(b) > 500_000; }
    let mods = game.status(b).aggregate_modifiers();
    match s.group {
        307 => mods.parry_rate_flat < 0.,
        308 => mods.hit_rate_flat < 0.,
        302 | 303 | 342 | 802 => game.status(a).aggregate_modifiers().quiet_level > 0 || mods.quiet_level > 0,
        1041 => game.status(b).weakened(BadStatusType::Poison, 100) < 100
            && game.status(b).weakened(BadStatusType::Stun, 100) == 100,
        1046 | 1047 => mods.phy_def_flat > 0. && mods.mag_def_flat == 0.,
        1048 | 1049 => mods.mag_def_flat > 0. && mods.phy_def_flat == 0.,
        _ => false,
    }
}
