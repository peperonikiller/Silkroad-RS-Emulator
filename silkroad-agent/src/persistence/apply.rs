use crate::comp::gold::GoldPouch;
use crate::comp::player::StatPoints;
use crate::comp::pos::Position;
use crate::comp::{Health, Mana};
use async_trait::async_trait;
use silkroad_game_base::{ChangeProvided, GlobalPosition, Heading, Stats};
use sqlx::PgPool;

#[async_trait]
pub trait ApplyToDatabase: Send + Sync {
    async fn apply(&self, character_id: u32, pool: &PgPool) -> Result<(), sqlx::Error>;
}

pub(crate) struct VitalSnapshot {
    position: GlobalPosition,
    heading: Heading,
    hp: u32,
    mp: u32,
    gold: Option<i64>,
}

impl VitalSnapshot {
    pub(super) fn skip_balance(&mut self) {
        self.gold = None;
    }

    pub(crate) fn new(position: &Position, health: &Health, mana: &Mana, gold: &GoldPouch) -> Self {
        Self {
            position: position.position(),
            heading: position.rotation(),
            hp: health.current_health,
            mp: mana.current_mana,
            gold: Some(gold.amount() as i64),
        }
    }
}

#[async_trait]
impl ApplyToDatabase for VitalSnapshot {
    async fn apply(&self, character_id: u32, pool: &PgPool) -> Result<(), sqlx::Error> {
        let location = self.position.to_local();
        sqlx::query(
            "UPDATE characters SET x = $1, y = $2, z = $3, region = $4, rotation = $5, current_hp = $6, current_mp = $7, gold = COALESCE($8, gold) WHERE id = $9",
        )
        .bind(location.1.x)
        .bind(location.1.y)
        .bind(location.1.z)
        .bind(location.0.id() as i16)
        .bind(u16::from(self.heading) as i16)
        .bind(self.hp as i32)
        .bind(self.mp as i32)
        .bind(self.gold)
        .bind(character_id as i32)
        .execute(pool)
        .await?;
        Ok(())
    }
}

pub struct StatsChange(Stats, u16);

impl ChangeProvided for StatPoints {
    type Change = StatsChange;

    fn as_change(&self) -> Self::Change {
        StatsChange(self.stats(), self.remaining_points())
    }
}

#[async_trait]
impl ApplyToDatabase for StatsChange {
    async fn apply(&self, character_id: u32, pool: &PgPool) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE characters SET strength = $1, intelligence = $2, stat_points = $3 WHERE id = $4",
            self.0.strength() as i16,
            self.0.intelligence() as i16,
            self.1 as i16,
            character_id as i32
        )
        .execute(pool)
        .await?;
        Ok(())
    }
}
