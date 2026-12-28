use super::*;
use crate::comp::{pos::Copied, EntityReference};

fn point(region: u16) -> Position {
    Position::new(
        LocalPosition(region.into(), Vector3::new(15., 20., 30.)).to_global(),
        Heading(0.),
    )
}

#[test]
fn one_per_site_and_only_on_the_first_four_floors() {
    let row = |npc_id, region, x| NpcPosition {
        npc_id,
        region,
        x,
        y: 1.,
        z: -200.,
    };
    let mut rows: Vec<_> = (14840..14846).map(|id| row(id, 0x8006, 20.)).collect();
    rows.extend([
        row(14862, 0x8006, 999.),
        row(14840, 0x8003, 20.),
        row(14864, 0x8002, 20.),
        row(14863, 0x8004, 28.),
        row(14862, 0x8004, 20.),
        row(14867, 0x8004, 20.),
        row(14867, 0x8004, 200.),
    ]);
    let s = sites(&rows);
    assert_eq!(s.len(), 3);
    assert_eq!(s[1].x, 20.);
    assert_eq!(s[2].x, 200.);
}

#[test]
fn independent_cooldowns_and_duplicate_deaths() {
    let now = Duration::from_secs(64);
    let make = |actor| Node {
        live: Some(actor),
        at: point(0x8006),
        ready: Duration::ZERO,
        base: 14840,
    };
    let one = Entity::from_bits(1);
    let two = Entity::from_bits(2);
    let mut a = make(one);
    let mut b = make(two);
    assert!(!a.broken(two, now));
    assert!(a.broken(one, now));
    assert!(!a.broken(one, now + Duration::from_secs(40)));
    assert!(b.broken(two, now + Duration::from_secs(1)));
    assert!(!a.available(now + Duration::from_millis(899999)));
    assert!(a.available(now + Duration::from_secs(900)));
    assert!(!b.available(now + Duration::from_secs(900)));
}

#[test]
fn blessings_end_on_same_floor_teleport_death_map_and_copy_change() {
    let pos = point(0x8006);
    let blessing = Blessed::here(&pos);
    assert!(!blessing.ended(&pos, false, false));
    assert!(blessing.ended(&pos, true, false));
    assert!(blessing.ended(&pos, false, true));
    assert!(blessing.ended(&point(0x8005), false, false));
    assert!(blessing.ended(
        &pos.inside(Copied::new(1.try_into().unwrap(), pos.position())),
        false,
        false
    ));
    assert!(!is_blessing(25051));
    assert!(!is_blessing(25074));
}

#[test]
#[ignore = "local SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2"]
fn packed_qin_statues() {
    let open = |var| {
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(var).unwrap(), crate::world::BLOWFISH_KEY)
            .unwrap()
    };
    let media = open("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    let rows: NpcPositionList = NpcPosition::from(&media).unwrap().into();
    let nav: Navmesh =
        silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |r| r.is_dungeon())
            .unwrap()
            .into();
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<EntityIdPool>()
        .init_resource::<ActionIdCounter>()
        .init_resource::<SynchronizationCollector>()
        .add_message::<EntityDeath>()
        .add_systems(Update, (populate, broken, maintain).chain());
    let mut counts = [0; 4];
    for row in sites(&rows) {
        let n = node(row, &nav).unwrap();
        assert_eq!(n.base, if row.region >= 0x8006 { 14840 } else { 14862 });
        counts[(0x8007 - row.region) as usize] += 1;
        app.world_mut().spawn(n);
    }
    println!("map B1-B4: {counts:?}");
    assert_eq!(counts, [10, 26, 32, 24]);
    for id in (14840..=14845).chain(14862..=14867) {
        let bless = Outcome::Blessing.skill(id).unwrap();
        let b = blessing(bless, 5, 1000, 1000);
        assert!(is_blessing(b.skill_id));
        assert_eq!(b.remaining_ms, 300000);
        let curse = Outcome::Curse.skill(id).unwrap();
        let effects = extract_skill_debuffs(curse);
        let guards = Outcome::Ambush.skill(id).unwrap();
        println!(
            "{id}: {:?} {} {:?}",
            effects,
            bless.ref_id,
            summons(guards).map(|m| m.ref_id())
        );
        assert!(effects.iter().any(|e| e.1 > 0), "{id} curse {}", curse.ref_id);
        assert!(summons(guards).is_some(), "{id} guards {}", guards.ref_id);
        match (id - first(if id < 14862 { 0x8007 } else { 0x8004 }).unwrap()) % 6 {
            0 => assert!(b.mods.hit_rate_pct > 0. && b.mods.parry_rate_pct > 0.),
            1 => assert!(b.mods.strength.0 > 0 && b.mods.intelligence.0 > 0),
            2 => assert!(b.mods.phy_def_pct > 0. && b.mods.mag_def_pct > 0.),
            3 => assert_eq!((b.bonus_hp, b.bonus_mp), (50, 50)),
            4 => assert!(b.mods.resistance.is_some()),
            _ => assert!(bless.params.iter().any(|p| matches!(p, SkillParam::Interval(2000)))),
        }
    }
    app.update();
    app.update();
    let w = app.world_mut();
    let actors: Vec<_> = w
        .query_filtered::<(Entity, &GameEntity, &Position), With<Statue>>()
        .iter(w)
        .map(|(e, id, at)| (e, *id, *at))
        .collect();
    assert_eq!(actors.len(), 92);
    for &(e, id, at) in &actors {
        assert!(
            (first(at.location().region().id()).unwrap()..first(at.location().region().id()).unwrap() + 6)
                .contains(&id.ref_id)
        );
        assert!(w.get::<RandomStroll>(e).is_none());
        assert!(w.get::<GoalTracker>(e).is_none());
    }
    let player_id = GameEntity {
        unique_id: 800000,
        ref_id: 1907,
    };
    let at = actors[0].2;
    let player = w
        .spawn((
            Player::for_test("Hunter"),
            player_id,
            at,
            Health::new(1000),
            Mana::with_max(1000),
            ActiveStatusEffects::default(),
        ))
        .id();
    // A second nearby player has no right to the final-blow effect.
    let witness = w
        .spawn((
            Player::for_test("Witness"),
            GameEntity {
                unique_id: 800001,
                ref_id: 1907,
            },
            at,
            Health::new(1000),
            Mana::with_max(1000),
            ActiveStatusEffects::default(),
        ))
        .id();
    for &(e, id, _) in &actors {
        w.write_message(EntityDeath {
            died: EntityReference(e, id),
            killer: Some(EntityReference(player, player_id)),
        });
    }
    app.update();
    let w = app.world_mut();
    let unaffected = w.get::<ActiveStatusEffects>(witness).unwrap();
    assert!(unaffected.buffs.is_empty());
    assert_eq!(unaffected.bad_status.bitmask_u32(), 0);
    let mut guards = 0;
    for (goal, pos) in w.query::<(&GoalTracker, &Position)>().iter(w) {
        assert_eq!(goal.attack_target(), Some(player));
        assert_eq!(pos.location().region(), at.location().region());
        assert!(actors.iter().any(|(_, _, site)| site.distance_to(pos) == 0.));
        guards += 1;
    }
    assert_eq!(guards % 3, 0);
    for &(e, _, _) in &actors {
        w.despawn(e);
    }
    assert!(w
        .query::<&Node>()
        .iter(w)
        .all(|n| n.live.is_none() && n.ready == RESPAWN));
    w.resource_mut::<Time>().advance_by(RESPAWN - Duration::from_millis(1));
    app.update();
    let w = app.world_mut();
    assert_eq!(w.query::<&Statue>().iter(w).count(), 0);
    w.resource_mut::<Time>().advance_by(Duration::from_millis(1));
    app.update();
    let w = app.world_mut();
    assert_eq!(w.query::<&Statue>().iter(w).count(), 92);
    for n in w.query::<&Node>().iter(w) {
        assert_eq!(w.get::<Position>(n.live.unwrap()).unwrap().distance_to(&n.at), 0.);
    }
}
