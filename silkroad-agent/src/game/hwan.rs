use crate::{
    agent::component::{Agent, MovementState},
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
use silkroad_protocol::world::{BerserkRequest, BodyState, CharacterPointsUpdate, EntityUpdateState};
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
        &mut Agent,
        &Leveled,
        Option<&super::boosters::Boosters>,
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
    for (entity, ge, _, _, hp, mut status, mut movement, mut agent, ..) in &mut players {
        if let Some(end) = status.frenzy_until {
            if hp.is_dead() || now >= end {
                status.frenzy_until = None;
                **movement = MovementSpeed::Running;
                collector.send_update(Update::update_all(
                    entity,
                    EntityUpdateState::body(ge.unique_id, BodyState::None),
                ));
            } else if agent.berserk_speed != agent.running_speed * 2. {
                agent.berserk_speed = agent.running_speed * 2.;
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
        let Ok((_, _, client, mut player, hp, status, _, _, lvl, _)) = players.get_mut(killer.0) else {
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
        let Ok((entity, ge, client, mut player, hp, mut status, mut movement, mut agent, _, boosters)) =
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
        if event.input.0 != 1
            || player.character.berserk_points < 5
            || hp.is_dead()
            || status.is_action_blocked()
            || status.is_berserk()
            || super::disguise::is_disguised(&status)
        {
            continue;
        }
        player.character.berserk_points = 0;
        save(&player, &mut writes);
        let longer = boosters.map_or(Duration::ZERO, |running| running.longer_berserk(super::inventory::current_unix_ms()));
        status.frenzy_until = Some(now + Duration::from_secs(60) + longer);
        agent.berserk_speed = agent.running_speed * 2.;
        **movement = MovementSpeed::Berserk;
        client.send(CharacterPointsUpdate::Berserk {
            amount: 0,
            source: ge.unique_id,
        });
        collector.send_update(Update::update_all(
            entity,
            EntityUpdateState::body(ge.unique_id, BodyState::Berserk { enhanced: false }),
        ));
    }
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
