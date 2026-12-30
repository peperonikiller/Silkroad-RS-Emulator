//! How often a character entered a battlefield today. The day is the UTC day
//! of the database.
use super::data::{Arena, ENTRIES_PER_DAY};
use sqlx::PgPool;
use std::collections::HashMap;

fn per_day(gate: u16) -> u8 {
    Arena::of_gate(gate.into()).and_then(|arena| arena.tomb.as_ref()).map_or(ENTRIES_PER_DAY, |depth| depth.entries)
}

/// Takes one entry. False when none is left.
pub(super) async fn take(pool: &PgPool, character: u32, gate: u16) -> Result<bool, sqlx::Error> {
    let done = sqlx::query(
        "INSERT INTO character_dungeon_entries AS e (character_id, gate, day, entries)
         VALUES ($1, $2, (now() AT TIME ZONE 'utc')::date, 1)
         ON CONFLICT (character_id, gate) DO UPDATE SET
           entries = CASE WHEN e.day = EXCLUDED.day THEN e.entries + 1 ELSE 1 END, day = EXCLUDED.day
         WHERE e.day <> EXCLUDED.day OR e.entries < $3",
    )
    .bind(character as i32)
    .bind(gate as i16)
    .bind(i16::from(per_day(gate)))
    .execute(pool)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Gives an entry back that was not used.
pub(super) async fn give_back(pool: &PgPool, character: u32, gate: u16) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE character_dungeon_entries SET entries = entries - 1
         WHERE character_id = $1 AND gate = $2 AND day = (now() AT TIME ZONE 'utc')::date AND entries > 0",
    )
    .bind(character as i32)
    .bind(gate as i16)
    .execute(pool)
    .await
    .map(|_| ())
}

/// Entries that this character has left today, for each of these gates.
pub(super) async fn left_at<const N: usize>(
    pool: &PgPool, character: u32, gates: [u16; N],
) -> Result<[u8; N], sqlx::Error> {
    let used: Vec<(i16, i16)> = sqlx::query_as(
        "SELECT gate, entries FROM character_dungeon_entries
         WHERE character_id = $1 AND gate = ANY($2) AND day = (now() AT TIME ZONE 'utc')::date",
    )
    .bind(character as i32)
    .bind(gates.map(|gate| gate as i16).to_vec())
    .fetch_all(pool)
    .await?;
    Ok(gates.map(|gate| {
        let used = used.iter().find(|row| row.0 == gate as i16).map_or(0, |row| row.1);
        per_day(gate).saturating_sub(used.clamp(0, 255) as u8)
    }))
}

/// Entries that are left today, for each of these characters.
pub(super) async fn left(pool: &PgPool, characters: Vec<i32>, gate: u16) -> Result<HashMap<u32, u8>, sqlx::Error> {
    let used: Vec<(i32, i16)> = sqlx::query_as(
        "SELECT character_id, entries FROM character_dungeon_entries
         WHERE character_id = ANY($1) AND gate = $2 AND day = (now() AT TIME ZONE 'utc')::date",
    )
    .bind(&characters)
    .bind(gate as i16)
    .fetch_all(pool)
    .await?;
    let mut left: HashMap<_, _> = characters.into_iter().map(|id| (id as u32, per_day(gate))).collect();
    for (character, entries) in used {
        left.insert(character as u32, per_day(gate).saturating_sub(entries.clamp(0, 255) as u8));
    }
    Ok(left)
}
