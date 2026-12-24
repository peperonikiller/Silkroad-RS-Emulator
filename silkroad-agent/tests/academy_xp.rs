use silkroad_agent_persistence::{CharacterPersistence, SavedProgression};

#[tokio::test]
#[ignore = "Requires loopback PostgreSQL. All tables are session-local."]
async fn graduation_xp_is_cleared_only_by_the_save_that_includes_it() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("ACADEMY_TEST_DATABASE_URL")?;
    assert!(url.contains("@127.0.0.1:"));
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await?;
    sqlx::raw_sql(
        "SET search_path TO pg_temp;
        CREATE TEMP TABLE characters(id int primary key,level smallint,max_level smallint,exp bigint,sp_exp int,sp int);
        CREATE TEMP TABLE local_academy_graduation(apprentice int primary key,pending_xp int);
        INSERT INTO characters(id,exp) VALUES (1,0);
        INSERT INTO local_academy_graduation VALUES (1,2000000);",
    )
    .execute(&db)
    .await?;
    let repo = CharacterPersistence::new(db.clone());
    for (credited, xp, pending) in [(false, 0, 2_000_000), (true, 2_000_000, 0), (true, 2_000_000, 0)] {
        repo.save_progression(
            1,
            SavedProgression {
                level: 40,
                max_level: 40,
                exp: xp,
                sp_exp: 0,
                sp: silkroad_agent_persistence::SavedPoints::Known(0),
                stats: None,
                settled_quests: vec![],
                academy_xp_applied: credited,
            },
        )
        .await?;
        let actual: (i64, i32) =
            sqlx::query_as("SELECT exp,pending_xp FROM characters JOIN local_academy_graduation ON apprentice=id")
                .fetch_one(&db)
                .await?;
        assert_eq!(actual, (xp as i64, pending));
    }
    Ok(())
}
