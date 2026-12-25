use silkroad_agent_persistence::{CharacterOwner, CharacterPersistence, CharacterRace, NewCharacter, NewCharacterItem};
use std::collections::BTreeMap;

#[tokio::test]
#[ignore = "requires migrated local PostgreSQL, uses session-local temporary tables"]
async fn accessories_survive_creation_and_world_join() -> Result<(), Box<dyn std::error::Error>> {
    // Shadow all character tables on every connection. Override serial defaults
    // so the live character and item sequences are also left alone.
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                let schema = "SET search_path TO pg_temp, public;
                     CREATE TEMP TABLE characters (LIKE public.characters INCLUDING DEFAULTS);
                     ALTER TABLE characters ALTER id SET DEFAULT 1;
                     CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING DEFAULTS);
                     CREATE TEMP SEQUENCE test_items;
                     ALTER TABLE character_items ALTER id SET DEFAULT nextval('test_items');
                     CREATE UNIQUE INDEX equipment_slots ON character_items(character_id, slot);
                     CREATE TEMP TABLE character_masteries (LIKE public.character_masteries);
                     CREATE TEMP TABLE character_skills (LIKE public.character_skills);
                     CREATE TEMP TABLE hotbar_entries (LIKE public.hotbar_entries);
                     CREATE TEMP TABLE character_quests (LIKE public.character_quests);
                     CREATE TEMP TABLE character_macro_settings (LIKE public.character_macro_settings);";
                for statement in schema.split_terminator(';') {
                    sqlx::query(statement.trim()).execute(&mut *conn).await?;
                }
                Ok(())
            })
        })
        .connect(&std::env::var("DATABASE_URL")?)
        .await?;
    let repo = CharacterPersistence::new(db.clone());
    let owner = CharacterOwner {
        user_id: 1,
        server_id: 1,
    };
    // Distinct rings catch swaps. Include the special slot and first bag slot.
    // 13 to 15 and 253 are avatar clothes, 16 is the Devil's Spirit.
    let slots = [
        (8, 800), (9, 43952), (10, 43955), (11, 43949), (12, 1805), (13, 23289), (14, 23293), (15, 24154),
        (16, 24391), (17, 62), (253, 10144),
    ];
    repo.create(NewCharacter {
        owner,
        name: "SlotTest".into(),
        race: CharacterRace::Chinese,
        reference_id: 1907,
        scale: 68,
        level: 110,
        max_level: 110,
        strength: 129,
        intelligence: 129,
        stat_points: 327,
        current_hp: 100,
        current_mp: 100,
        x: 0.,
        y: 0.,
        z: 0.,
        region: 25000,
        beginner_mark: false,
        gold: 0,
        items: slots
            .iter()
            .map(|&(slot, reference_id)| NewCharacterItem {
                reference_id,
                slot,
                upgrade_level: 0,
                variance: None,
                amount: 1,
            })
            .collect(),
    })
    .await?;
    let stored: Vec<(i16, i32)> = sqlx::query_as("SELECT slot, item_obj_id FROM character_items ORDER BY slot")
        .fetch_all(&db)
        .await?;
    assert_eq!(
        stored,
        [
            (8, 43952), (9, 43955), (10, 43949), (11, 1805), (12, 800), (13, 23289), (14, 23293), (15, 24154),
            (16, 24391), (17, 62), (253, 10144),
        ]
    );
    let roster = repo.character_list(owner).await?;
    let equipped: BTreeMap<_, _> = roster[0]
        .equipped_items
        .iter()
        .map(|i| (i.slot, i.reference_id))
        .collect();
    let shown = slots.iter().copied().filter(|(slot, _)| ![16, 17].contains(slot));
    assert_eq!(equipped, shown.collect());
    for _ in 0..2 {
        let player = repo.world_join(owner, "SlotTest").await?;
        let inventory: BTreeMap<_, _> = player.items.iter().map(|i| (i.slot, i.reference_id)).collect();
        assert_eq!(inventory, BTreeMap::from(slots));
    }
    Ok(())
}
