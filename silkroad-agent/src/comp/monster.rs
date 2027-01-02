use crate::agent::component::{Agent, MovementState};
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::comp::damage::DamageReceiver;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health};
use crate::world::monster_data::is_town;
use bevy::prelude::*;
use cgmath::MetricSpace;
use rand::{rng, RngExt};
use silkroad_definitions::rarity::EntityRarity;
use silkroad_game_base::GlobalLocation;
use std::ops::Range;
use std::time::Duration;

#[derive(Component, Copy, Clone)]
pub struct Monster {
    pub target: Option<Entity>,
    pub rarity: EntityRarity,
}

#[derive(Component, Copy, Clone)]
pub enum SpawnedBy {
    Spawner(Entity),
    Player(Entity),
    /// GM test summon. Preserve ownership for removal without awarding loot or XP.
    Test(Entity),
    Monster(Entity),
    Ambush { owner: Entity, cart: Entity, target: Entity },
    /// Woken by the item of a quest, by character ID. It only counts for the quest and is worth
    /// nothing else.
    Quest(u32),
    /// Seasonal instance and wave slot (None for a roaming Snow Slave).
    Winter(i64, Option<u8>),
    /// Guards the key of this team in "Capture the Flag", by match.
    KeyGuard { game: u64, team: u8 },
    Styria { game: u64, team: u8 },
    Caravan,
    /// Called by a Monster Summon Scroll. It pays like any other and leaves after five minutes.
    Scroll,
    /// Hired by the guild that owns a fortress.
    Fortress,
    None,
}

impl SpawnedBy {
    /// Whether the death of this monster gives experience, loot and berserk points.
    pub(crate) fn pays(origin: Option<&Self>) -> bool {
        !matches!(origin, Some(Self::Caravan | Self::Quest(_) | Self::Winter(..) | Self::KeyGuard { .. } | Self::Styria { .. } | Self::Test(_) | Self::Fortress))
    }
}

#[derive(Bundle)]
pub struct MonsterBundle {
    pub(crate) monster: Monster,
    pub(crate) health: Health,
    pub(crate) position: Position,
    pub(crate) entity: GameEntity,
    pub(crate) visibility: Visibility,
    pub(crate) spawner: SpawnedBy,
    pub(crate) navigation: Agent,
    pub(crate) state_queue: AgentStateQueue,
    pub(crate) movement_state: MovementState,
    pub(crate) damage_receiver: DamageReceiver,
    pub(crate) status: ActiveStatusEffects,
}

#[derive(Bundle)]
pub struct MonsterAiBundle {
    pub(crate) stroll: RandomStroll,
    pub(crate) goal: GoalTracker,
}

#[derive(Component)]
pub struct RandomStroll {
    pub(crate) home: GlobalLocation,
    /// The floor of the home in a dungeon, where several can lie above each other.
    pub(crate) home_floor: Option<f32>,
    pub(crate) center: GlobalLocation,
    pub(crate) radius: f32,
    pub(crate) leash: f32,
    pub(crate) sight: f32,
    /// One delay per spawn, independent of wandering and the player's arrival.
    pub(crate) sight_delay: Duration,
    pub(crate) returning: bool,
    /// Runs from the way home until the monster is healed or fights again.
    pub(crate) mending: Option<Mending>,
    pub(crate) movement_timer_range: Range<u64>,
    pub(crate) check_timer: Timer,
}

/// How a monster heals after a fight: nothing for a while, then evenly to full health.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mending {
    since: Duration,
    /// Damage it had taken by then. More of it is a new attack.
    damage: u64,
    missing: u32,
    healed: u32,
}

impl Mending {
    pub(crate) const REST: Duration = Duration::from_secs(30);
    pub(crate) const LENGTH: Duration = Duration::from_secs(60);

    pub(crate) fn new(now: Duration, damage: u64) -> Self {
        Self { since: now, damage, missing: 0, healed: 0 }
    }

    /// The health that is due now, in steps of a second. An attack starts the rest again.
    pub(crate) fn due(&mut self, now: Duration, damage: u64, missing: u32) -> u32 {
        if damage > self.damage {
            *self = Self::new(now, damage);
        }
        self.damage = damage;
        let Some(healing) = now.saturating_sub(self.since).checked_sub(Self::REST) else { return 0 };
        if self.missing == 0 {
            self.missing = missing;
        }
        if healing >= Self::LENGTH {
            return missing;
        }
        let total = (u64::from(self.missing) * healing.as_secs() / Self::LENGTH.as_secs()) as u32;
        let step = total - self.healed;
        self.healed = total;
        step
    }
}

impl RandomStroll {
    pub fn new(origin: GlobalLocation, radius: f32, timer_range: Range<u64>) -> Self {
        Self {
            home: origin,
            home_floor: None,
            center: origin,
            radius,
            leash: radius,
            sight: 0.0,
            sight_delay: Duration::from_secs(5),
            returning: false,
            mending: None,
            movement_timer_range: timer_range.clone(),
            check_timer: Timer::new(Duration::from_secs(rng().random_range(timer_range)), TimerMode::Once),
        }
    }

    pub(crate) fn in_pursuit_area(&self, location: GlobalLocation) -> bool {
        !is_town(location.region()) && self.center.0.distance2(location.0) <= self.leash * self.leash
    }
}
