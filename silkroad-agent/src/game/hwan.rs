use crate::{
    agent::component::MovementState,
    comp::{
        exp::Leveled, monster::{Monster, SpawnedBy}, net::Client, player::Player, status::ActiveStatusEffects, GameEntity, Health,
    },
    event::EntityDeath,
    ext::DbPool,
    input::PlayerInputEvent,
    persistence::ProgressionWrites,
    sync::{SynchronizationCollector, Update},
    tasks::TaskCreator,
    world::WorldData,
};
use bevy::prelude::*;
use rand::RngExt;
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_game_base::MovementSpeed;
use silkroad_protocol::world::{BerserkRequest, BerserkResponse, BodyState, CharacterPointsUpdate, EntityUpdateState};
use std::{collections::HashMap, time::Duration};

/// The rank of the berserk mode, 0 to 6. The quests of the Test Arena and those after them give it,
/// and it never falls. Every player has this component from the login on.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BerserkLevel(pub(crate) u8);

#[derive(Default)]
pub(crate) struct Timers {
    pub alchemy_until: Duration,
    skills: HashMap<u32, Duration>,
    pub items: HashMap<u32, Duration>,
    next: Duration,
    /// End of the current swing. Moving or switching targets may cut the
    /// animation short, but the next attack still waits for this.
    swing_until: Duration,
}
impl Timers {
    pub(crate) fn reset_skills(&mut self) {
        self.skills.clear();
        self.next = Duration::ZERO;
    }

    pub fn swing(&mut self, recovery: Duration, now: Duration) {
        self.swing_until = now + recovery;
    }
    pub fn swing_remaining(&self, now: Duration) -> Option<Duration> {
        self.swing_until.checked_sub(now).filter(|left| !left.is_zero())
    }
    pub fn blocked(&self, group: u32, now: Duration) -> bool {
        self.next > now || self.skills.get(&group).is_some_and(|end| *end > now)
    }
    pub fn cast(&mut self, group: u32, cooldown: u32, delay: u32, now: Duration) {
        self.skills.retain(|_, end| *end > now);
        if cooldown > 0 {
            self.skills.insert(group, now + Duration::from_millis(cooldown.into()));
        }
        self.next = self.next.max(now + Duration::from_millis(delay.into()));
    }
}

// Local balance pending a verified live server rate. One roll per killing blow.
fn charge(points: u8, gap: u8, rarity: EntityRarityType, roll: u32, king: bool) -> u8 {
    let weight = match rarity {
        EntityRarityType::Unique | EntityRarityType::Unique2 => return 5,
        EntityRarityType::Giant => 5,
        EntityRarityType::Elite => 2,
        _ => 1,
    };
    let chance = (800u32 >> gap.saturating_sub(3).min(5)).max(25) * weight;
    let chance = if king { chance * 120 / 100 } else { chance };
    (points + u8::from(roll < chance)).min(5)
}
pub(crate) fn update(
    orders: Option<Res<super::inventory::checkout::Pending>>,
    mut players: Query<(
        Entity,
        &GameEntity,
        &Client,
        &mut Player,
        &Health,
        &mut ActiveStatusEffects,
        &mut MovementState,
        &Leveled,
        Option<&super::boosters::Boosters>,
        Has<super::recovery::Recovery>,
    )>,
    monsters: Query<(&Monster, Option<&SpawnedBy>)>,
    mut deaths: MessageReader<EntityDeath>,
    mut requests: MessageReader<PlayerInputEvent<BerserkRequest>>,
    time: Res<Time>,
    collector: Res<SynchronizationCollector>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut writes: ResMut<ProgressionWrites>,
) {
    let now = time.elapsed();
    let save = |player: &Player, writes: &mut ProgressionWrites| {
        let id = player.character.id as i32;
        let n = i16::from(player.character.berserk_points);
        let db = (**pool).clone();
        writes.save(&tasks, player.user.id, "berserk points", move || {
            let db = db.clone();
            async move {
                sqlx::query("UPDATE characters SET berserk_points=$1 WHERE id=$2")
                    .bind(n)
                    .bind(id)
                    .execute(&db)
                    .await
                    .map(drop)
            }
        });
    };
    for (entity, ge, _, _, hp, mut status, mut movement, _, _, loading) in &mut players {
        // Nobody would tell the own client, which then keeps the mode of its spawn message.
        if loading {
            continue;
        }
        if let Some(end) = status.frenzy_until {
            if hp.is_dead() || now >= end {
                status.frenzy_until = None;
                **movement = MovementSpeed::Running;
                collector.send_update(Update::update_all(
                    entity,
                    EntityUpdateState::body(ge.unique_id, BodyState::None),
                ));
            }
        }
    }
    for death in deaths.read() {
        let Some(killer) = death.killer.as_ref() else { continue };
        let Ok((mob, origin)) = monsters.get(death.died.0) else { continue };
        if !SpawnedBy::pays(origin) {
            continue;
        }
        let Some(data) = WorldData::characters().find_id(death.died.1.ref_id) else {
            continue;
        };
        let Ok((_, _, client, mut player, hp, status, _, lvl, ..)) = players.get_mut(killer.0) else {
            continue;
        };
        // A kill must not enqueue a stale partial gauge behind a full refill.
        if orders.as_ref().is_some_and(|orders| orders.refilling(killer.0)) {
            continue;
        }
        let old = player.character.berserk_points;
        if old >= 5 || hp.is_dead() || status.is_berserk() {
            continue;
        }
        let amount = charge(
            old,
            lvl.current_level().saturating_sub(data.level),
            mob.rarity.kind(),
            rand::rng().random_range(0..10000),
            crate::game::academy::honor::active(&status, crate::game::academy::honor::KING),
        );
        if amount != old {
            player.character.berserk_points = amount;
            client.send(CharacterPointsUpdate::Berserk {
                amount,
                source: death.died.1.unique_id,
            });
            save(&player, &mut writes);
        }
    }
    for event in requests.read() {
        let Ok((entity, ge, client, mut player, hp, mut status, mut movement, _, boosters, _)) =
            players.get_mut(event.player)
        else {
            continue;
        };
        tracing::info!(
            uid = ge.unique_id,
            mode = event.input.0,
            points = player.character.berserk_points,
            "70A7 Berserk"
        );
        if event.input.0 != 1 || player.character.berserk_points < 5 || hp.is_dead() || status.is_berserk() {
            continue;
        }
        // The client waits for nothing and has no text for the other reasons.
        if super::disguise::is_disguised(&status) {
            client.send(BerserkResponse::TRANSFORMED);
            continue;
        }
        if status.is_action_blocked() {
            continue;
        }
        player.character.berserk_points = 0;
        save(&player, &mut writes);
        let longer = boosters.map_or(Duration::ZERO, |running| running.longer_berserk(super::inventory::current_unix_ms()));
        status.frenzy_until = Some(now + Duration::from_secs(60) + longer);
        **movement = MovementSpeed::Berserk;
        client.send(CharacterPointsUpdate::berserk(0));
        collector.send_update(Update::update_all(
            entity,
            EntityUpdateState::body(ge.unique_id, BodyState::Berserk { enhanced: false }),
        ));
    }
}
/// The gauge stays full, and only the owner reads why. Without a fitting text nothing is sent.
#[test]
fn a_transformed_player_reads_why_no_berserk_starts() {
    let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
    let _guard = runtime.enter();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<SynchronizationCollector>()
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .add_message::<EntityDeath>()
        .add_message::<PlayerInputEvent<BerserkRequest>>()
        .add_systems(Update, update);
    let [(player, peer), (_, other)] = [1, 2].map(|id| {
        let (player, peer) = crate::chat::fixture::join(&mut app, id, &format!("Rage{id}"));
        app.world_mut().entity_mut(player).insert((
            GameEntity { unique_id: id, ref_id: 1907 },
            (Health::new(100), ActiveStatusEffects::default(), MovementState::default_player(), Leveled::new(95, 95)),
        ));
        (player, peer)
    });
    let ask = |app: &mut App, points, mode| {
        app.world_mut().get_mut::<Player>(player).unwrap().character.berserk_points = points;
        app.world_mut().write_message(PlayerInputEvent::new(player, BerserkRequest(mode)));
        app.update();
        crate::chat::fixture::received::<BerserkResponse>(&peer)
    };
    let look = super::disguise::monster_look_for_test();
    app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().buffs.push(look);
    for _ in 0..2 {
        assert_eq!(ask(&mut app, 5, 1), [BerserkResponse::TRANSFORMED]);
        assert_eq!(app.world().get::<Player>(player).unwrap().character.berserk_points, 5);
        assert!(!app.world().get::<ActiveStatusEffects>(player).unwrap().is_berserk());
    }
    assert!(ask(&mut app, 4, 1).is_empty(), "the look is not the reason");
    assert!(ask(&mut app, 5, 0).is_empty());
    app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().buffs.clear();
    assert!(ask(&mut app, 4, 1).is_empty());
    assert!(ask(&mut app, 5, 1).is_empty(), "the body state tells of a success");
    assert!(app.world().get::<ActiveStatusEffects>(player).unwrap().is_berserk());
    assert!(ask(&mut app, 5, 1).is_empty());
    assert!(crate::chat::fixture::received::<BerserkResponse>(&other).is_empty());
}

/// `synchronize_updates` sends nothing to a player who is still loading. The end of the mode
/// has to wait, or the own client keeps the look of the spawn message.
#[test]
fn the_end_of_the_mode_waits_for_a_loading_player() {
    use super::recovery::Recovery;
    let runtime = std::sync::Arc::new(tokio::runtime::Builder::new_current_thread().build().unwrap());
    let _context = runtime.enter();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<super::party::Parties>()
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .add_message::<EntityDeath>()
        .add_message::<PlayerInputEvent<BerserkRequest>>()
        .add_systems(Update, (update, crate::sync::synchronize_updates).chain());
    let (player, peer) = crate::chat::fixture::join(&mut app, 1, "Rage");
    app.world_mut().entity_mut(player).insert((
        GameEntity { unique_id: 1, ref_id: 1907 },
        (Health::new(100), ActiveStatusEffects::default(), MovementState::default_player(), Leveled::new(95, 95)),
        crate::comp::visibility::Visibility::with_radius(500.),
        Recovery::for_test(),
    ));
    app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().frenzy_until = Some(Duration::from_secs(60));
    let mut after = |app: &mut App, seconds| {
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(seconds));
        app.update();
        let told = crate::chat::fixture::received::<EntityUpdateState>(&peer).len();
        (app.world().get::<ActiveStatusEffects>(player).unwrap().is_berserk(), told)
    };
    assert_eq!(after(&mut app, 59), (true, 0));
    assert_eq!(after(&mut app, 2), (true, 0), "still loading");
    app.world_mut().entity_mut(player).remove::<Recovery>();
    assert_eq!(after(&mut app, 0), (false, 1), "the own client reads the end");
    assert_eq!(after(&mut app, 1), (false, 0));
}

#[test]
fn swing_recovery_ends_exactly_on_time_and_does_not_block_support_casts() {
    let ms = Duration::from_millis;
    let mut t = Timers::default();
    assert_eq!(t.swing_remaining(ms(0)), None);
    t.swing(ms(400), ms(100));
    assert_eq!(t.swing_remaining(ms(150)), Some(ms(350)));
    assert!(!t.blocked(218, ms(150)));
    assert_eq!(t.swing_remaining(ms(500)), None);
}
#[test]
fn charge_and_reuse() {
    let mut t = Timers::default();
    let ms = Duration::from_millis;
    t.cast(218, 4000, 100, ms(1));
    assert!(t.blocked(218, ms(4000)));
    assert!(!t.blocked(218, ms(4001)));
    assert!(t.blocked(1, ms(100)));
    assert!(!t.blocked(1, ms(101)));
    assert_eq!(charge(0, 20, EntityRarityType::Unique, 9999, false), 5);
    assert_eq!(charge(4, 0, EntityRarityType::Giant, 3999, false), 5);
    assert_eq!(charge(1, 0, EntityRarityType::Elite, 1600, false), 1);
}

#[test]
fn honor_king_scales_chance_without_changing_cap() {
    assert_eq!(charge(0, 0, EntityRarityType::Elite, 1919, true), 1);
    assert_eq!(charge(0, 0, EntityRarityType::Elite, 1920, true), 0);
    assert_eq!(charge(0, 0, EntityRarityType::Elite, 1919, false), 0);
    assert_eq!(charge(5, 0, EntityRarityType::Elite, 0, true), 5);
}
