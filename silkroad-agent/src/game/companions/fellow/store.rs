//! The own table of fellow pets, and what else one of their actions stores.
use super::super::pet::Pet;
use super::super::store::PetWrite;
use super::Fellow;
use std::collections::HashMap;

type Row = (i64, i16, i32, i64, i32, i64, i64, i64, i64);

pub(in crate::game::companions) async fn load<'a>(
    pool: impl sqlx::Executor<'a, Database = sqlx::Postgres>, character: u32,
) -> Result<HashMap<i64, Fellow>, sqlx::Error> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT f.pet_id, f.level, f.satiety, f.stored_sp, f.sp_rest, f.auto_skills, f.full_until, f.rested_at, f.hunger_ns
         FROM character_fellows f JOIN character_pets p ON p.id = f.pet_id WHERE p.character_id = $1",
    )
    .bind(character as i32)
    .fetch_all(pool)
    .await?;
    // The table has a check for the range of every number.
    Ok(rows
        .into_iter()
        .map(|(id, level, satiety, stored_sp, sp_rest, auto_skills, full_until, rested_at, hunger_ns)| {
            let fellow = Fellow {
                level: level as u8,
                satiety: satiety as u32,
                stored_sp: stored_sp as u32,
                sp_rest: sp_rest as u16,
                auto_skills: auto_skills as u32,
                full_until,
                rested_at,
                since_meal: std::time::Duration::from_nanos(hunger_ns as u64),
                worn: [0; 2],
            };
            (id, fellow)
        })
        .collect())
}

pub(in crate::game::companions) async fn save(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, id: i64, fellow: &Fellow,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO character_fellows (pet_id, level, satiety, stored_sp, sp_rest, auto_skills, full_until, rested_at, hunger_ns)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (pet_id) DO UPDATE SET level = EXCLUDED.level, satiety = EXCLUDED.satiety,
             stored_sp = EXCLUDED.stored_sp, sp_rest = EXCLUDED.sp_rest, auto_skills = EXCLUDED.auto_skills,
             full_until = EXCLUDED.full_until, rested_at = EXCLUDED.rested_at, hunger_ns = EXCLUDED.hunger_ns",
    )
    .bind(id)
    .bind(i16::from(fellow.level))
    .bind(fellow.satiety as i32)
    .bind(i64::from(fellow.stored_sp))
    .bind(i32::from(fellow.sp_rest))
    .bind(i64::from(fellow.auto_skills))
    .bind(fellow.full_until)
    .bind(fellow.rested_at)
    .bind(fellow.since_meal.as_nanos() as i64)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Changes in the same transaction as the pet.
#[derive(Clone, Default)]
pub(in crate::game::companions) struct Also {
    /// A growth pet that became this fellow pet.
    pub retired: Option<u64>,
    /// The other pet of a level transfer.
    pub other: Option<Box<PetWrite>>,
    /// The skill points of the master.
    pub points: Option<u32>,
}

impl Also {
    pub fn other(character: u32, pet: &Pet) -> Self {
        Self { other: Some(Box::new(PetWrite::of(character, &mut pet.clone()))), ..Self::default() }
    }

    pub async fn apply(
        &self, tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, character: u32,
    ) -> Result<(), sqlx::Error> {
        // RETURNING makes a missing row an error, which rolls everything back.
        if let Some(retired) = self.retired {
            sqlx::query(
                "DELETE FROM character_pets p WHERE id = $1 AND character_id = $2 AND NOT summoned
                     AND NOT EXISTS (SELECT 1 FROM character_pet_items WHERE pet_id = p.id)
                 RETURNING id",
            )
            .bind(retired as i64)
            .bind(character as i32)
            .fetch_one(&mut **tx)
            .await?;
        }
        if let Some(points) = self.points {
            sqlx::query("UPDATE characters SET sp = $1 WHERE id = $2 RETURNING id")
                .bind(points as i32)
                .bind(character as i32)
                .fetch_one(&mut **tx)
                .await?;
        }
        match &self.other {
            Some(other) => other.apply(tx).await,
            None => Ok(()),
        }
    }
}
