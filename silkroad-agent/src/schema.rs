//! Tables and columns that this agent reads through queries checked only at run
//! time. Without them players would be refused at login or lose the use of their
//! items, so the agent does not start. This does not depend on the switches.
use sqlx::PgPool;
use std::collections::HashSet;

/// Migration, table and one column that this migration creates.
const NEEDED: &[(&str, &str, &str)] = &[
    ("20261227000002_consignment", "consignment_listings", "id"),
    ("20261227000003_companions", "character_pets", "expires_at"),
    ("20261227000003_companions", "character_pet_items", "pet_id"),
    ("20261227000004_jobs", "character_jobs", "alias"),
    ("20261227000005_block_list", "character_block", "character_id"),
    ("20261227000006_pet_growth", "character_pets", "hunger"),
    ("20261227000007_academy", "local_academy", "id"),
    ("20261227000007_academy", "local_academy_member", "academy_id"),
    ("20261227000007_academy", "local_academy_wait", "character_id"),
    ("20261227000009_guild_extras", "local_guild", "notice"),
    ("20261227000009_guild_extras", "local_guild_member", "contribution"),
    ("20261227000010_guild_storage", "local_guild_storage", "guild_id"),
    ("20261227000010_guild_storage", "local_guild_storage_items", "guild_id"),
    ("20261227000011_guild_unions", "local_alliance", "id"),
    ("20261227000011_guild_unions", "local_alliance_guild", "guild_id"),
    ("20261227000014_crafting", "character_recipes", "character_id"),
    ("20261227000016_guild_history", "local_guild_spending", "guild_id"),
    ("20261227000016_guild_history", "local_guild_election", "guild_id"),
    ("20261227000017_mail_sender", "personal_mail", "sender_id"),
    ("20261227000018_guild_election_winner", "local_guild_election", "winner"),
    ("20261227000019_pet_health", "character_pets", "hp"),
    ("20261228000003_academy_rewards", "local_academy_member", "entry_level"),
    ("20261228000003_academy_rewards", "local_academy_graduation", "pending_xp"),
    ("20261228000003_academy_rewards", "local_academy_honor", "points"),
    ("20261229000010_titles", "character_titles", "title_id"),
    ("20261229000010_titles", "character_worn_title", "title_id"),
    ("20261229000010_titles", "character_title_progress", "condition_id"),
    ("20261229000013_guild_war", "local_guild_war", "ended_at"),
    ("20261229000014_guild_roles", "local_guild_member", "role"),
    ("20261229000015_guild_crests", "local_guild_crest", "pixels"),
    ("20261229000015_guild_crests", "local_alliance_crest", "pixels"),
    ("20261229000017_event_claims", "character_event_claims", "event"),
    ("20261229000021_survival_records", "character_survival_records", "matching"),
    ("20261229000023_dungeon_entries", "character_dungeon_entries", "entries"),
    ("20261229000026_fortress", "local_fortress", "tax_rate"),
    ("20261229000026_fortress", "local_fortress_income", "amount"),
    ("20261229000028_owner_rules", "account_event_claims", "uses"),
    ("20261229000029_quest_repeats", "character_quests", "completions"),
    ("20261229000031_specialty_sack", "characters", "specialty_boxes"),
    ("20261230130000_academy_honor", "local_academy_standing", "evaluation"),
    ("20261230130000_academy_honor", "local_academy_ranking", "rank"),
    ("20261230130000_academy_honor", "local_academy_training", "started"),
    ("20261230130000_academy_honor", "local_academy_share", "expires"),
    ("20261231000100_fellow_pets", "character_fellows", "rested_at"),
    ("20261231000100_fellow_pets", "character_fellows", "hunger_ns"),
    ("20261231020000_berserk_level", "characters", "berserk_level"),
    ("20261231030000_fortress_war", "local_fortress_applicant", "side"),
    ("20261231030000_fortress_war", "local_fortress_war", "holder"),
    ("20261231163000_silk_mall", "silk_wallet", "premium"),
    ("20261231163000_silk_mall", "silk_journal", "request_id"),
    ("20261231163000_silk_mall", "silk_catalog", "price"),
    ("20261231163000_silk_mall", "silk_settings", "hourly"),
    ("20261231170000_community_shop", "silk_catalog", "icon_png"),
    ("20261231170000_community_shop", "road_remember", "expires"),
    ("20261231170000_community_shop", "road_launcher_cover", "png"),
    ("20261231171000_premium_time", "character_boosters", "ticket_hit"),
    ("20261231172000_mall_capacity", "characters", "mall_bag_expanded"),
    ("20261231172000_mall_capacity", "account_chest", "mall_expansions"),
    ("20261231173000_account_pets", "character_pets", "storage_user_id"),
    ("20261231200000_egypt_temple", "local_temple_points", "points"),
    ("20261231200000_egypt_temple", "local_temple_period", "entrants"),
    ("20261231210000_character_hunt", "character_hunt", "offline"),
    ("20261231224500_fortress_cave", "local_fortress_cave", "created"),
    ("20261231225000_job_caravans", "characters", "job_caravan_id"),
    ("20261231230000_recipe_cooldowns", "character_recipes", "ready_at"),
    ("20261231230500_fortress_defences", "local_fortress", "employed"),
    ("20261231230500_fortress_defences", "local_fortress_structure", "ready_at"),
    ("20261231230500_fortress_defences", "local_fortress_guard", "region"),
    ("20261231231000_title_end", "character_titles", "expires_at"),
    ("20261231231500_stall_decorations", "character_stall_decorations", "item_ref_id"),
    ("20261231234000_quest_times", "character_quests", "due_at"),
    ("20261231234000_quest_times", "character_quests", "supplied_day"),
    ("20261231235500_convoy_manifest", "job_caravan_carts", "cargo"),
    ("20261231237000_collection_books", "character_collections", "pages"),
    ("20261231238000_fortress_production", "local_fortress_production", "started_at"),
    ("20261231240000_guild_war_members", "local_guild_war_member", "deaths"),
    ("20270101034500_silk_afk", "silk_settings", "afk_minutes"),
    ("20270101034500_silk_afk", "silk_wallet", "idle"),
];

pub(crate) async fn missing_migrations(pool: &PgPool) -> Result<Vec<&'static str>, sqlx::Error> {
    // Asks what an unqualified name in a query means, whatever the schema is called.
    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT c.relname::text, a.attname::text FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid
         WHERE pg_table_is_visible(c.oid) AND a.attnum > 0 AND NOT a.attisdropped",
    )
    .fetch_all(pool)
    .await?;
    Ok(missing(&columns.into_iter().collect()))
}

fn missing(columns: &HashSet<(String, String)>) -> Vec<&'static str> {
    let absent = |table: &str, column: &str| !columns.contains(&(table.to_owned(), column.to_owned()));
    let mut names: Vec<_> =
        NEEDED.iter().filter(|(_, table, column)| absent(table, column)).map(|&(name, ..)| name).collect();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_migration_of_these_systems_is_looked_for() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../migrations");
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "sql"))
            .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
            // Later migrations belong to other work and need no entry here.
            .filter(|name| {
                ("20261227000002".."20261227000020").contains(&name.as_str())
                    || name == "20261228000003_academy_rewards"
                    || name == "20261229000031_specialty_sack"
                    || name == "20261230130000_academy_honor"
                    || name == "20261231000100_fellow_pets"
                    || name == "20261231020000_berserk_level"
                    || name == "20261231030000_fortress_war"
                    || name == "20261231163000_silk_mall"
                    || name == "20261231170000_community_shop"
                    || name == "20261231171000_premium_time"
                    || name == "20261231172000_mall_capacity"
                    || name == "20261231173000_account_pets"
                    || name == "20261231200000_egypt_temple"
                    || name == "20261231210000_character_hunt"
                    || name == "20261231224500_fortress_cave"
                    || name == "20261231225000_job_caravans"
                    || name == "20261231230500_fortress_defences"
                    || name == "20261231230000_recipe_cooldowns"
                    || name == "20261231230500_fortress_defences"
                    || name == "20261231231000_title_end"
                    || name == "20261231231500_stall_decorations"
                    || name == "20261231234000_quest_times"
                    || name == "20261231240000_guild_war_members"
                    || name == "20261231235500_convoy_manifest"
                    || name == "20261231237000_collection_books"
                    || name == "20261231238000_fortress_production"
                    || name == "20270101034500_silk_afk"
                    || ("20261229000001".."20261229000030").contains(&name.as_str())
            })
            .collect();
        files.sort();
        // Nothing is there, so every file is named, once and in its order.
        assert_eq!(missing(&HashSet::new()), files);
        for (name, table, column) in NEEDED {
            let sql = std::fs::read_to_string(format!("{folder}/{name}.sql")).unwrap();
            let words: HashSet<&str> = sql.split(|c: char| !c.is_alphanumeric() && c != '_').collect();
            assert!(words.contains(table) && words.contains(column), "{name}: {table}.{column}");
        }
    }

    #[test]
    fn only_the_missing_migration_is_named() {
        let mut columns: HashSet<_> =
            NEEDED.iter().map(|(_, table, column)| ((*table).to_owned(), (*column).to_owned())).collect();
        assert!(missing(&columns).is_empty());
        columns.remove(&("character_pets".to_owned(), "hunger".to_owned()));
        assert_eq!(missing(&columns), ["20261227000006_pet_growth"]);
    }
}
