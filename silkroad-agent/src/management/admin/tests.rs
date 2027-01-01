use super::*;
use serde_json::Value;
use crate::{
    population::CapacityController,
    world::{WorldData, BLOWFISH_KEY},
};
use pk2_sync::sync::readonly::Pk2;

#[test]
#[ignore = "Needs a migrated test database, local Media.pk2 and an isolated test process"]
fn console_player_round_trip() {
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let media = PathBuf::from(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap());
    WorldData::load_data_from(&Pk2::open_readonly(&media, BLOWFISH_KEY).unwrap()).unwrap();
    runtime.block_on(async {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        // One private connection, shadow all tables, no permanent data or sequence writes.
        sqlx::raw_sql(
            "CREATE TEMP TABLE characters (LIKE public.characters INCLUDING DEFAULTS);
            CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING DEFAULTS);
            ALTER TABLE character_items ALTER COLUMN id DROP DEFAULT, ALTER COLUMN id ADD GENERATED ALWAYS AS IDENTITY;
            CREATE TEMP TABLE character_quests (LIKE public.character_quests);
            CREATE TEMP TABLE character_masteries (LIKE public.character_masteries);
            CREATE TEMP TABLE user_servers (LIKE public.user_servers INCLUDING DEFAULTS);
            CREATE TEMP TABLE character_jobs (LIKE public.character_jobs INCLUDING DEFAULTS);
            CREATE TEMP TABLE character_skills (LIKE public.character_skills INCLUDING DEFAULTS);
            INSERT INTO user_servers(user_id,server_id,job) VALUES (22,1,1),(22,2,2);
            CREATE TEMP TABLE smc_item_lookup (LIKE public.smc_item_lookup INCLUDING ALL);
            CREATE TEMP TABLE smc_player_actions (LIKE public.smc_player_actions INCLUDING ALL);
            INSERT INTO characters(id,charname,user_id,server_id,character_type,scale,level,stat_points,sp,exp)
            VALUES(1,'Example',22,1,1907,0,1,0,5,80),(2,'Example',33,2,1907,0,1,0,5,80)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let admin = Admin {
        loot: Default::default(),
            crests: true,
            jobs: true,
            mastery_caps: [3, 2],
            server: 1,
            cap: 110,
            pool: pool.clone(),
            queue: LoginQueue::new(CapacityController::new(5), 30),
            tasks: TaskCreator::from(runtime.clone()),
            shutdown: ShutdownRequest::default(),
            media: Arc::new(media),
            indexed: Arc::default(),
        };
        let tile = catalogue::map_tile(State(admin.clone()), Json(catalogue::Tile { region: 25000 })).await.unwrap();
        assert!(tile.0["png"].as_str().unwrap().starts_with("iVBOR"));
        assert!(catalogue::portraits(State(admin.clone())).await.unwrap().0["faces"]["1907"].is_string());
        sqlx::raw_sql(
            "CREATE TEMP TABLE local_guild(id int PRIMARY KEY,level smallint);
             CREATE TEMP TABLE local_guild_member(guild_id int,character_id int,grade int);
             CREATE TEMP TABLE local_guild_crest(guild_id int PRIMARY KEY,number int DEFAULT 41,pixels bytea);
             CREATE TEMP TABLE local_alliance(id int PRIMARY KEY,leader int);
             CREATE TEMP TABLE local_alliance_guild(guild_id int,alliance_id int);
             CREATE TEMP TABLE local_alliance_crest(alliance_id int PRIMARY KEY,number int DEFAULT 42,pixels bytea);
             INSERT INTO local_guild VALUES(1,4);
             INSERT INTO local_guild_member VALUES(1,1,3);
             INSERT INTO local_alliance VALUES(2,1);
             INSERT INTO local_alliance_guild VALUES(1,2),(3,2);
             INSERT INTO character_items(character_id,slot,item_obj_id,amount) VALUES
                (1,20,9268,1),(1,21,9269,1),(1,22,9270,1),(1,23,9271,1)"
        ).execute(&pool).await.unwrap();
        let crest = |account,alliance,expected,pixels| players::crest(State(admin.clone()), Json(players::Crest {
            account, character:1, guild:1, alliance, expected, pixels
        }));
        assert!(crest(33,false,0,Some(vec![1;256])).await.is_err());
        assert!(crest(22,true,0,Some(vec![1;256])).await.is_err());
        assert!(crest(22,false,0,Some(vec![1;255])).await.is_err());
        assert!(crest(22,false,0,Some(vec![1;256])).await.is_ok());
        assert!(crest(22,false,0,Some(vec![2;256])).await.is_err());
        assert!(crest(22,false,40,None).await.is_err());
        assert!(crest(22,false,41,None).await.is_ok());
        sqlx::query("UPDATE local_guild SET level=5").execute(&pool).await.unwrap();
        assert!(crest(22,true,0,Some(vec![2;256])).await.is_ok());
        assert!(crest(22,true,42,None).await.is_ok());
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM character_items").fetch_one(&pool).await.unwrap(),0);
        let search = |term: &str| {
            Json(Search {
                term: term.into(),
                offset: 0, min_level: None, max_level: None, family: None,
            })
        };
        let find = || players::players(State(admin.clone()), search("examp"));
        let found = find().await.unwrap().0;
        assert_eq!(found["players"].as_array().unwrap().len(), 1);
        let old = &found["players"][0]["revision"];
        let run = |rev: &Value, request: u32, action: Value| {
            players::change(
                State(admin.clone()),
                Json(
                    serde_json::from_value(json!({
            "id":1,"revision":rev,"request":format!("00000000-0000-4000-8000-{request:012}"),"action":action}))
                    .unwrap(),
                ),
            )
        };
        let set = json!({"kind":"Set","level":4,"sp":1234});
        let hold = admin.queue.hold_offline(22).unwrap();
        assert!(run(old, 1, set.clone()).await.is_err());
        drop(hold);
        assert!(run(old, 1, json!({"kind":"Set","level":111,"sp":1})).await.is_err());
        let updated = run(old, 1, set.clone()).await.unwrap().0;
        assert!(run(old, 2, set.clone()).await.is_err());
        let rev = &updated["revision"];
        assert!(run(rev, 1, set).await.is_err());
        assert_eq!(
            sqlx::query_as::<_, (i16, i16, i32, i64)>("SELECT level,stat_points,sp,exp FROM characters WHERE id=1")
                .fetch_one(&pool)
                .await
                .unwrap(),
            (4, 9, 1234, 0)
        );
        let items = catalogue::items(State(admin.clone()), search("Arrow")).await.unwrap().0;
        let items = serde_json::to_value(items).unwrap();
        assert!(items
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["icon"].as_str().is_some_and(|v| v.starts_with("iVBOR"))));
        let give = |quantity| json!({"kind":"Give","item":62,"quantity":quantity});
        assert!(run(rev, 2, give(32767)).await.is_err());
        let receipt = run(rev, 2, give(251)).await.unwrap().0;
        assert_eq!(receipt["slots"], json!([17, 18]));
        assert!(run(&receipt["revision"], 2, give(251)).await.is_err());
        assert_eq!(
            sqlx::query_scalar::<_, i16>("SELECT amount FROM character_items ORDER BY slot")
                .fetch_all(&pool)
                .await
                .unwrap(),
            vec![250, 1]
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM smc_player_actions")
                .fetch_one(&pool)
                .await
                .unwrap(),
            2
        );
        let gold = |mode: &str, amount: &str| json!({"kind":"Gold","mode":mode,"amount":amount});
        let r = &receipt["revision"];
        let saved = run(r, 3, gold("Set", "9007199254740993")).await.unwrap().0;
        assert_eq!(saved["gold"], "9007199254740993");
        assert!(run(r, 4, gold("Add", "3")).await.is_err());
        let rev = &saved["revision"];
        assert!(run(rev, 3, gold("Add", "3")).await.is_err());
        assert!(run(rev, 4, gold("Remove", "9007199254740994")).await.is_err());
        assert!(run(rev, 4, gold("Add", "9223372036854775807")).await.is_err());
        let add = run(rev, 4, gold("Add", "7")).await.unwrap().0;
        let sub = run(&add["revision"], 5, gold("Remove", "9")).await.unwrap().0;
        assert_eq!(sub["gold"], "9007199254740991");
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT gold FROM characters WHERE id=1").fetch_one(&pool).await.unwrap(),9007199254740991);
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM smc_player_actions WHERE new_gold IS NOT NULL").fetch_one(&pool).await.unwrap(),3);

        let boxes = |quantity: i32, capacity: i32| json!({"kind":"Specialty","quantity":quantity,"capacity":capacity});
        let rev = &sub["revision"];
        assert_eq!(found["players"][0]["pouch"]["capacity"], 0);
        assert!(run(rev, 6, boxes(1, 40)).await.is_err());
        sqlx::raw_sql("INSERT INTO character_jobs(character_id,server_id,alias) VALUES(1,1,'Example');
            INSERT INTO character_skills(character_id,skill_group_id,level) VALUES(1,985,1)")
            .execute(&pool).await.unwrap();
        let info = find().await.unwrap().0;
        assert_eq!(info["players"][0]["pouch"],json!({"slots":8,"capacity":40,"boxes":0,"blocked":null}));
        let hold = admin.queue.hold_offline(22).unwrap();
        assert!(run(rev, 6, boxes(7,40)).await.is_err());
        drop(hold);
        for n in [-1,0,41,i32::MAX] {
            assert!(run(rev, 6, boxes(n,40)).await.is_err());
        }
        let partial = run(rev,6,boxes(7,40)).await.unwrap().0;
        assert_eq!(partial["pouch"]["boxes"],7);
        assert!(run(rev,7,boxes(1,40)).await.is_err());
        let rev = &partial["revision"];
        assert!(run(rev,6,boxes(1,40)).await.is_err());
        assert!(run(rev,7,boxes(34,40)).await.is_err());
        let full = run(rev,7,boxes(33,40)).await.unwrap().0;
        assert_eq!(full["pouch"]["boxes"],40);
        assert!(full["pouch"]["blocked"].is_string());
        assert!(run(&full["revision"],8,boxes(1,40)).await.is_err());
        sqlx::raw_sql("UPDATE user_servers SET job=2;
            UPDATE character_skills SET level=4;
            UPDATE character_jobs SET level=101").execute(&pool).await.unwrap();
        let upgraded = find().await.unwrap().0;
        assert_eq!(upgraded["players"][0]["pouch"]["capacity"],120);
        assert!(run(&full["revision"],8,boxes(1,40)).await.is_err());
        sqlx::query("UPDATE characters SET job_target_trade=true WHERE id=1").execute(&pool).await.unwrap();
        let active = find().await.unwrap().0;
        assert!(active["players"][0]["pouch"]["blocked"].is_string());
        assert!(run(&active["players"][0]["revision"],8,boxes(80,120)).await.is_err());
        assert_eq!(sqlx::query_scalar::<_,i16>("SELECT specialty_boxes FROM characters ORDER BY id")
            .fetch_all(&pool).await.unwrap(),vec![40,0]);
        assert_eq!(sqlx::query_scalar::<_,i32>("SELECT quantity FROM smc_player_actions WHERE item_id=35024 ORDER BY quantity")
            .fetch_all(&pool).await.unwrap(),vec![7,33]);
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM character_items WHERE item_obj_id=35024")
            .fetch_one(&pool).await.unwrap(),0);
    });
}
