use crate::world::WorldData;
use serde_json::{json, Value};
use std::collections::HashMap;
// Also repair older assignments left by rank changes made in-game.
fn promote(settings: &mut Value, upgrades: &HashMap<u32, u32>) {
    let update = |id: &mut Value| {
        if let Some(to) = id
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .and_then(|v| upgrades.get(&v))
        {
            *id = json!(to);
        }
    };
    for field in ["skills", "buffSkills"] {
        if let Some(ids) = settings.get_mut(field).and_then(Value::as_array_mut) {
            let mut seen = std::collections::HashSet::new();
            for id in ids.iter_mut() {
                update(id)
            }
            ids.retain(|v| seen.insert(v.as_u64()));
        }
    }
    for field in ["imbue", "speedSkill"] {
        if let Some(id) = settings.get_mut(field) {
            update(id)
        }
    }
}

pub(crate) async fn upgrade(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: i32,
    group: u32,
    rank: u8,
) -> Result<(), sqlx::Error> {
    if rank < 2 {
        return Ok(());
    }
    let Some(to) = WorldData::skills()
        .iter()
        .find(|s| s.group == group && s.level == rank && !crate::agent::chain::is_follow_up(s.ref_id))
    else {
        return Ok(());
    };
    let map = WorldData::skills()
        .iter()
        .filter(|s| s.group == group && s.level < rank)
        .map(|s| (s.ref_id, to.ref_id))
        .collect();
    if let Some(mut settings) =
        sqlx::query_scalar::<_, Value>("SELECT settings FROM character_hunt WHERE character_id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?
    {
        let old = settings.clone();
        promote(&mut settings, &map);
        if old != settings {
            sqlx::query("UPDATE character_hunt SET settings=$2,revision=revision+1 WHERE character_id=$1")
                .bind(id)
                .bind(settings)
                .execute(&mut **tx)
                .await?;
        }
    }
    Ok(())
}
#[test]
fn rotations_keep_order_and_deduplicate_upgrades() {
    let mut settings = json!({"skills":[2,4,3],"buffSkills":[2,6],"speedSkill":2,"imbue":2,"items":[2]});
    promote(&mut settings, &HashMap::from([(2, 3)]));
    assert_eq!(
        settings,
        json!({"skills":[3,4],"buffSkills":[3,6],"speedSkill":3,"imbue":3,"items":[2]})
    );
}
