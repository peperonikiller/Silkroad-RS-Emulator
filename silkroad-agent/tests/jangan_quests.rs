use silkroad_agent_persistence::{
    CharacterOwner, CharacterPersistence, QuestState, QuestTransition as T, QuestWriteResult as R, SavedPoints, SavedProgression,
    SavedStats,
};
#[tokio::test]
#[ignore = "isolated local PostgreSQL progression test"]
async fn wang_pai_hunts() -> Result<(), Box<dyn std::error::Error>> {
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::query("SET search_path TO pg_temp").execute(conn).await?;
                Ok(())
            })
        })
        .connect(&std::env::var("DATABASE_URL")?)
        .await?;
    sqlx::raw_sql("CREATE TEMP TABLE characters(id int primary key,user_id int,server_id int,deletion_end timestamp,level smallint,max_level smallint,exp bigint,sp_exp int,sp int,strength smallint,intelligence smallint,stat_points smallint);
 INSERT INTO characters (id,user_id,server_id) VALUES (1,1,1);
 CREATE TEMP TABLE character_quests(character_id int,quest_id int,state smallint,reward_pending boolean default false,objective_counts smallint[] default '{}',primary key(character_id,quest_id))").execute(&db).await?;
    let repo = CharacterPersistence::new(db.clone());
    sqlx::query("CREATE TEMP TABLE character_items(character_id int, slot smallint,item_obj_id int,amount smallint,upgrade_level smallint,variance bigint, primary key(character_id,slot))").execute(&db).await?;
    let advance=|id,action,items| repo.transition_quest(CharacterOwner{user_id:1,server_id:1},1,id,action,items);
    let change=|slot,before,after|silkroad_agent_persistence::QuestInventorySlot{slot,before,after};
    let parcel=vec![change(13,None,Some((40108,1))),change(14,None,Some((40109,1)))];
    assert!(matches!(advance(1165,T::AcceptDelivery,parcel.clone()).await?,R::Saved(row) if row.state==QuestState::Ready));
    assert!(matches!(advance(1165,T::AcceptDelivery,parcel).await?,R::Rejected));
    assert!(matches!(advance(1165,T::Complete,vec![change(13,Some((40108,1)),None),change(14,None,None)]).await?,R::Rejected));
    assert!(matches!(advance(1165,T::Abandon,vec![change(13,Some((40108,1)),None),change(14,Some((40109,1)),None)]).await?,R::Abandoned));
    advance(1163,T::Accept,vec![]).await?;
    for index in [1u8,0] {
        for n in 0..35 {
            let item=40105+u32::from(index);
            let result=advance(1163,T::Collect{index,needed:35,total:70},vec![change(13+index,(n>0).then_some((item,n)),Some((item,n+1)))]).await?;
            assert!(matches!(result,R::Saved(row) if (row.state==QuestState::Ready)==(index==0 && n==34)));
        }
    }
    assert!(matches!(advance(1163,T::Complete,vec![change(13,Some((40105,35)),Some((38989,5))),change(14,Some((40106,35)),None)]).await?,R::Saved(row) if row.reward_pending));
    assert!(matches!(advance(1163,T::Complete,vec![]).await?,R::Rejected));
    let mut exp = 0;
    let mut sp = 0;
    for (id, first, second, xp, points) in [
        (1130, 6, 7, 1156, 3),
        (1131, 12, 16, 3526, 5),
        (1132, 10, 12, 3737, 4),
        (1133, 10, 12, 3737, 4),
    ] {
        let step = |action| {
            repo.transition_quest(
                CharacterOwner {
                    user_id: 1,
                    server_id: 1,
                },
                1,
                id,
                action,
                vec![],
            )
        };
        step(T::Accept).await?;
        assert!(matches!(step(T::Complete).await?, R::Rejected));
        assert!(matches!(step(T::Abandon).await?, R::Abandoned));
        step(T::Accept).await?;
        for (index, needed) in [(0, first), (1, second)] {
            for _ in 0..=needed {
                step(T::CreditKill {
                    index,
                    needed,
                    total: first + second,
                })
                .await?;
            }
        }
        let R::Saved(row) = step(T::Complete).await? else {
            panic!("turn-in failed")
        };
        assert_eq!(row.objective_counts, vec![first, second]);
        assert_eq!(row.state, QuestState::Completed);
        assert!(row.reward_pending);
        assert!(matches!(step(T::Complete).await?, R::Rejected));
        exp += xp;
        sp += points;
        repo.save_progression(
            1,
            SavedProgression {
                level: 8,
                max_level: 8,
                exp,
                sp_exp: 0,
                sp: SavedPoints::Known(sp),
                stats: Some(SavedStats { strength: 27, intelligence: 27, points: 21 }),
                settled_quests: vec![id],
                academy_xp_applied: false,
            },
        )
        .await?;
        assert!(matches!(step(T::Accept).await?, R::Rejected));
        let stored=sqlx::query_as::<_,(i16,bool)>("SELECT state,reward_pending FROM character_quests WHERE character_id=1 AND quest_id=$1").bind(id as i32).fetch_one(&db).await?;
        assert_eq!(stored,(QuestState::Completed as i16,false));
    }
    // Points gained during another transaction: repeated saves add them once.
    let stored = std::sync::Arc::default();
    for amount in [4, 4, 6] {
        let gained = SavedPoints::Gained { amount, stored: std::sync::Arc::clone(&stored) };
        let stats = Some(SavedStats { strength: 27, intelligence: 27, points: 21 });
        repo.save_progression(1, SavedProgression { level: 8, max_level: 8, exp, sp_exp: 0, sp: gained, stats, academy_xp_applied: false, settled_quests: vec![] })
            .await?;
        let total: i32 = sqlx::query_scalar("SELECT sp FROM characters WHERE id=1").fetch_one(&db).await?;
        assert_eq!(total as u32, sp + amount);
    }
    sqlx::query("UPDATE characters SET sp=$1 WHERE id=1").bind(sp as i32).execute(&db).await?;
    assert_eq!(
        sqlx::query_as::<_, (i64, i32)>("SELECT exp,sp FROM characters WHERE id=1")
            .fetch_one(&db)
            .await?,
        (12156, 16)
    );
    assert_eq!(
        sqlx::query_as::<_, (i16, i16, i16)>("SELECT strength,intelligence,stat_points FROM characters WHERE id=1")
            .fetch_one(&db)
            .await?,
        (27, 27, 21)
    );
    Ok(())
}

#[tokio::test]
#[ignore = "isolated local PostgreSQL inventory expansion test"]
async fn hotan_expansion_fee_is_atomic() -> Result<(), Box<dyn std::error::Error>> {
    use silkroad_agent_persistence::QuestInventorySlot;

    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| Box::pin(async move {
            sqlx::query("SET search_path TO pg_temp").execute(conn).await?;
            Ok(())
        }))
        .connect(&std::env::var("DATABASE_URL")?)
        .await?;
    sqlx::raw_sql(
        "CREATE TEMP TABLE characters(id int primary key, user_id int, server_id int, deletion_end timestamp, gold bigint);
         CREATE TEMP TABLE character_quests(character_id int, quest_id int, state smallint,
            reward_pending boolean default false, objective_counts smallint[] default '{}',
            PRIMARY KEY(character_id,quest_id));
         CREATE TEMP TABLE character_items(character_id int, slot smallint, item_obj_id int, amount smallint,
            upgrade_level smallint, variance bigint, PRIMARY KEY(character_id, slot));
         INSERT INTO characters VALUES (1,1,1,NULL,15000);
         INSERT INTO character_quests(character_id,quest_id,state,objective_counts) VALUES (1,222,2,'{30}');
         INSERT INTO character_items VALUES (1,62,10134,30,0,NULL);",
    ).execute(&db).await?;
    let repo = CharacterPersistence::new(db.clone());
    let complete = |balance, count| repo.transition_quest(
        CharacterOwner { user_id: 1, server_id: 1 }, 1, 222,
        T::CompletePaid { balance, price: 10_000 },
        vec![QuestInventorySlot { slot: 62, before: Some((10134, count)), after: None }],
    );
    let state = || sqlx::query_as::<_, (i64, i16, i64)>(
        "SELECT gold, state, (SELECT count(*) FROM character_items)
         FROM characters JOIN character_quests ON character_id = id WHERE id=1 AND quest_id=222",
    ).fetch_one(&db);
    assert!(matches!(complete(9_999, 30).await?, R::Rejected));
    assert!(matches!(complete(15_000, 29).await?, R::Rejected));
    assert_eq!(state().await?, (15_000, 2, 1));
    assert!(matches!(complete(15_000, 30).await?, R::Saved(row) if row.state == QuestState::Completed));
    assert_eq!(state().await?, (5_000, 3, 0));
    assert!(matches!(complete(15_000, 30).await?, R::Rejected));
    assert_eq!(state().await?, (5_000, 3, 0));
    // A conversation reward settles its gold with the completed row. Stale
    // repeats and an overflowing pouch must leave the database unchanged.
    let owner = || CharacterOwner { user_id: 1, server_id: 1 };
    assert!(matches!(repo.transition_quest(owner(),1,424,T::AcceptDelivery,vec![]).await?,R::Saved(_)));
    let award=|balance|repo.transition_quest(owner(),1,424,T::CompleteReward{balance,gold:2340},vec![]);
    assert!(matches!(award(i64::MAX as u64).await?,R::Rejected));
    assert!(matches!(award(5000).await?,R::Saved(row) if row.reward_pending));
    assert!(matches!(award(7340).await?,R::Rejected));
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT gold FROM characters WHERE id=1").fetch_one(&db).await?,7340);
    // Wallets above the old 32-bit limit can still settle a turn-in.
    sqlx::query("UPDATE character_quests SET state=2,reward_pending=false WHERE quest_id=424").execute(&db).await?;
    assert!(matches!(award(i32::MAX as u64).await?,R::Saved(_)));
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT gold FROM characters WHERE id=1").fetch_one(&db).await?,2_147_485_987);
    Ok(())
}

#[tokio::test]
#[ignore = "isolated local PostgreSQL Goods Supplier test"]
async fn supplier_bundle_is_atomic_and_unique() -> Result<(), Box<dyn std::error::Error>> {
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::query("SET search_path TO pg_temp").execute(conn).await?;
                Ok(())
            })
        })
        .connect(&std::env::var("DATABASE_URL")?)
        .await?;
    sqlx::raw_sql("CREATE TEMP TABLE characters(id int primary key,user_id int,server_id int,deletion_end timestamp,level smallint,max_level smallint,exp bigint,sp_exp int,sp int);
 INSERT INTO characters (id,user_id,server_id) VALUES (1,1,1);
 CREATE TEMP TABLE character_quests(character_id int,quest_id int,state smallint,reward_pending boolean default false,objective_counts smallint[] default '{}',primary key(character_id,quest_id))").execute(&db).await?;
    let repo = CharacterPersistence::new(db.clone());
    sqlx::query("CREATE TEMP TABLE character_items(character_id int, slot smallint,item_obj_id int,amount smallint,upgrade_level smallint,variance bigint, primary key(character_id,slot))").execute(&db).await?;
    let advance=|id,action,items| repo.transition_quest(CharacterOwner{user_id:1,server_id:1},1,id,action,items);
    let change=|slot,before,after|silkroad_agent_persistence::QuestInventorySlot{slot,before,after};
    let bundle = || (13..=16).map(|slot| change(slot, None, Some((26040, 1)))).collect();
    sqlx::query("INSERT INTO character_items VALUES (1,16,12,1,0,NULL)").execute(&db).await?;
    assert!(matches!(advance(1108,T::ClaimGift,bundle()).await?, R::Rejected));
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM character_items").fetch_one(&db).await?, 1);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM character_quests").fetch_one(&db).await?, 0);
    sqlx::query("DELETE FROM character_items WHERE slot = 16").execute(&db).await?;
    assert!(matches!(advance(1108,T::ClaimGift,bundle()).await?, R::Saved(row) if row.state == QuestState::Completed && !row.reward_pending));
    let other_slots = (17..=20).map(|slot| change(slot,None,Some((26040,1)))).collect();
    assert!(matches!(advance(1108,T::ClaimGift,other_slots).await?, R::Rejected));
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM character_items").fetch_one(&db).await?, 4);
    Ok(())
}
